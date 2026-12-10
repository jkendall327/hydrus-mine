#!/usr/bin/env bash
# The local development loop. Fast enough to run after every change.
#
#   scripts/dev.sh slint            compile the .slint files only (~10 s)
#   scripts/dev.sh ui               build the generated UI crates on their own, in
#                                   turn (no-op when fresh; minutes after a .slint edit)
#   scripts/dev.sh gui [FILTER...]  GUI tests whose names match a filter, e.g.
#                                   `export_files::` (~20 s after a Rust edit)
#   scripts/dev.sh model [FILTER]   hydrus-gui-model tests matching FILTER
#   scripts/dev.sh test CRATE...    every test of the named crates
#   scripts/dev.sh lint [CRATE...]  rustfmt (applied) and strict Clippy on the named
#                                   crates (default: crates changed vs origin/master)
#   scripts/dev.sh pre-push         lint the changed crates, slint check, test the
#                                   changed crates; the GUI crate's whole suite
#                                   if it (or anything it uses) changed
#   scripts/dev.sh run STORE        build and run the desktop client (and the
#                                   hydrus program it starts) on a store directory
#
# Why the UI crates are built on their own: the UI is ~87 MB of generated Rust,
# split over several crates (generated/hydrus-gui-ui-core, -options,
# -dialogs-N, re-exported by hydrus-gui-ui) because one rustc run over all of it peaks near
# 13 GB. Cargo starts compiling hydrus-gui while a UI crate's code generation is
# still running, and the two together do not fit in 16 GB. Building them first,
# one at a time, avoids the overlap. The hydrus-workspace-hack crate makes those
# solo builds resolve the same features as the full graph, so the artifacts are
# reused.
#
# DEV_UI=interpreted builds hydrus-gui on the interpreted UI instead
# (generated/hydrus-gui-interpreted, hydrus-gui's `interpreted-ui` feature):
# the .slint files read by Slint's interpreter at run time behind wrappers with
# the generated types' names and methods, so there are no UI crates to build
# (seconds, not minutes, after a .slint edit) and the same Rust code and tests
# run on it. It is for this local loop: CI and releases use the compiled UI.
# Its windows keep their file's compiled definition for as long as they live,
# and a test's leftover windows outlive it, so the whole GUI suite is run one
# process per test module there rather than in one process that runs out of
# memory (HYDRUS_UI_LEAKS=1 names the windows that outlive their test).
#
# Environment: DEV_JOBS (default 4) is the Cargo job count. DEV_LANE names a
# GUI test lane (crates/hydrus-gui/tests/lane_<name>.rs) for `gui` and `lint`
# to use instead of the shared `gui` test binary, for agents sharing one
# checkout (see AGENTS.md, "Several agents at once").
set -euo pipefail
cd "$(dirname "$0")/.."

jobs=${DEV_JOBS:-4}

# Incremental state under target/debug/incremental grows by gigabytes a day
# and a full disk makes unrelated tests fail strangely (SQLite cannot open
# its database). Below 5 GB free, drop it; the next build is slower, not wrong.
free_gb=$(df -BG --output=avail . | tail -1 | tr -dc '0-9')
if [ "${free_gb:-99}" -lt 5 ] && [ -d target/debug/incremental ]; then
  echo "dev.sh: only ${free_gb} GB free; removing target/debug/incremental" >&2
  rm -rf target/debug/incremental
fi
gui_test=${DEV_LANE:+lane_$DEV_LANE}
gui_test=${gui_test:-gui}
cargo_() { cargo "$1" --locked -j "$jobs" "${@:2}"; }

# Which UI hydrus-gui is built on, and Cargo's flags for it.
case "${DEV_UI:-compiled}" in
  compiled) ui_flags=() ;;
  interpreted) ui_flags=(--no-default-features --features interpreted-ui) ;;
  *) echo "dev.sh: DEV_UI is 'compiled' (the default) or 'interpreted'" >&2; exit 2 ;;
esac
interpreted() { [ ${#ui_flags[@]} -gt 0 ]; }

slint_check() {
  # (the built checker runs directly: `cargo run` would wait for Cargo's lock
  # while another build, such as the first UI build, holds it)
  local bin=target/tools/debug/slint-check
  if [ -x "$bin" ] && [ -z "$(find tools/slint-check -newer "$bin" -type f -print -quit)" ]; then
    "$bin"
  elif pgrep -f 'crate-name hydrus_gui_ui' >/dev/null; then
    # (building the checker beside the ~13 GB UI-crate compile runs a 16 GB
    # machine out of memory and the kernel kills the UI build)
    echo "dev.sh slint: the UI crate is compiling and the checker is not built yet;" >&2
    echo "  building the checker now would run out of memory. Retry when it finishes." >&2
    exit 1
  else
    cargo run -q --manifest-path tools/slint-check/Cargo.toml --target-dir target/tools
  fi
}

build_ui() {
  # (the interpreted UI is 4 MB of wrappers that Cargo builds with hydrus-gui)
  if interpreted; then return; fi
  # (each alone, in order: the core crate first, as the others import it, and
  # the facade last)
  local dir
  cargo_ build -p hydrus-gui-ui-core
  for dir in generated/hydrus-gui-ui-*; do
    [ "$dir" = generated/hydrus-gui-ui-core ] || cargo_ build -p "${dir#generated/}"
  done
  cargo_ build -p hydrus-gui-ui
}

# The GUI test binary's tests, one process per test module, $jobs at a time:
# the whole suite on the interpreted UI (see the top of this file).
gui_by_module() {
  local bin logs failed=0 passed=0 module log
  cargo_ test -p hydrus-gui "${ui_flags[@]}" --test "$gui_test" --no-run
  bin=$(cargo_ test -p hydrus-gui "${ui_flags[@]}" --test "$gui_test" --no-run \
    --message-format=json 2>/dev/null | sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' | tail -1)
  [ -x "$bin" ] || { echo "dev.sh: cannot find the GUI test binary" >&2; exit 1; }
  logs=target/gui-by-module
  rm -rf "$logs" && mkdir -p "$logs"
  logs=$(cd "$logs" && pwd)
  (cd crates/hydrus-gui && "$bin" --list --format terse) | sed -n 's/: test$//p' > "$logs/tests"
  # (run where Cargo runs a package's tests: in the package's directory)
  sed 's/::.*//' "$logs/tests" | sort -u |
    (cd crates/hydrus-gui && CARGO_MANIFEST_DIR=$PWD BIN=$bin LOGS=$logs \
      xargs -P "$jobs" -I{} bash -c '
        mapfile -t tests < <(grep "^$1::" "$LOGS/tests")
        "$BIN" --exact "${tests[@]}" > "$LOGS/$1.log" 2>&1 || echo "$1" >> "$LOGS/failed"
      ' _ {}) || true
  for log in "$logs"/*.log; do
    passed=$((passed + $(sed -n 's/^test result: .* \([0-9]*\) passed.*/\1/p' "$log" | tail -1)))
  done
  if [ -s "$logs/failed" ]; then
    while read -r module; do
      failed=$((failed + $(grep -c '^test .* FAILED$' "$logs/$module.log" || true)))
      echo "---- $module ($logs/$module.log)"
      # (a module that was killed has no summary: show how its log ends)
      sed -n '/^failures:$/,$p' "$logs/$module.log" | grep . || tail -5 "$logs/$module.log"
    done < "$logs/failed"
    echo "gui tests by module: $passed passed; $failed failed ($(wc -l < "$logs/failed") modules; logs in $logs)"
    exit 1
  fi
  echo "gui tests by module: $passed passed; 0 failed (logs in $logs)"
}

# Every test of hydrus-gui.
test_gui_crate() {
  local file name
  if ! interpreted; then
    cargo_ test -p hydrus-gui
    return
  fi
  cargo_ test -p hydrus-gui "${ui_flags[@]}" --lib --bins
  for file in crates/hydrus-gui/tests/*.rs; do
    name=$(basename "$file" .rs)
    case "$name" in
      lane_*) ;;
      gui) gui_by_module ;;
      *) cargo_ test -p hydrus-gui "${ui_flags[@]}" --test "$name" ;;
    esac
  done
}

base_commit() {
  # (a fresh clone of a branch may not have origin/master; without it every
  # crate would look unchanged and pre-push would check nothing)
  if ! git rev-parse -q --verify origin/master >/dev/null; then
    git fetch -q origin master:refs/remotes/origin/master >&2 ||
      { echo "dev.sh: cannot find or fetch origin/master; name the crates" >&2; exit 2; }
  fi
  git merge-base HEAD origin/master
}

changed_crates() {
  local base
  base=$(base_commit)
  { git diff --name-only "$base"; git ls-files --others --exclude-standard; git diff --name-only; } |
    sed -n 's|^crates/\([^/]*\)/.*|\1|p' | sort -u | grep -v '^hydrus-gui-ui$' || true
}

# Crates whose change can break hydrus-gui (everything it depends on).
gui_inputs='hydrus-core hydrus-store hydrus-parse hydrus-net hydrus-download hydrus-downloader-exchange hydrus-search hydrus-duplicates hydrus-media hydrus-import hydrus-gui-model hydrus-gui hydrus-workspace-hack'

lint() {
  local crates=("$@")
  if [ ${#crates[@]} -eq 0 ]; then
    mapfile -t crates < <(changed_crates)
  fi
  # (in a lane, the checkout is shared: format only what the integrator
  # commits, never other agents' files; elsewhere, format everything)
  if [ -z "${DEV_LANE:-}" ]; then cargo fmt --all; fi
  if [ ${#crates[@]} -eq 0 ]; then
    echo "lint: no changed crates"
    return
  fi
  local args=() gui=0
  for c in "${crates[@]}"; do
    if [ "$c" = hydrus-gui ] && { [ -n "${DEV_LANE:-}" ] || interpreted; }; then
      gui=1
    else
      args+=(-p "$c")
    fi
  done
  if [ ${#args[@]} -gt 0 ]; then cargo_ clippy "${args[@]}" --all-targets -- -D warnings; fi
  # (in a lane, lint hydrus-gui's library and only that lane's tests, so other
  # agents' unfinished lanes cannot fail this; hydrus-gui on its own too when
  # it is built on the interpreted UI, as that is its feature alone)
  if [ $gui = 1 ] && [ -n "${DEV_LANE:-}" ]; then
    cargo_ clippy -p hydrus-gui "${ui_flags[@]}" --lib --bins --test "$gui_test" -- -D warnings
  elif [ $gui = 1 ]; then
    cargo_ clippy -p hydrus-gui "${ui_flags[@]}" --all-targets -- -D warnings
  fi
}

case "${1:-}" in
  slint) slint_check ;;
  ui) build_ui ;;
  gui)
    shift
    build_ui
    if [ $# -eq 0 ] && interpreted; then
      gui_by_module
    elif [ $# -eq 0 ]; then
      cargo_ test -p hydrus-gui --test "$gui_test"
    else
      for f in "$@"; do
        cargo_ test -p hydrus-gui "${ui_flags[@]}" --test "$gui_test" -- "$f"
      done
    fi
    ;;
  model)
    shift
    cargo_ test -p hydrus-gui-model --test model -- "$@"
    ;;
  test)
    shift
    for c in "$@"; do
      if [ "$c" = hydrus-gui ]; then
        build_ui
        test_gui_crate
      else
        cargo_ test -p "$c"
      fi
    done
    ;;
  run)
    shift
    build_ui
    # (the client starts `hydrus serve`, the program beside it, for downloads,
    # subscriptions, folders and the Client API)
    cargo_ build -p hydrus-cli
    cargo_ run -p hydrus-gui "${ui_flags[@]}" -- "$@"
    ;;
  lint)
    shift
    lint "$@"
    ;;
  pre-push)
    mapfile -t crates < <(changed_crates)
    if git diff --name-only "$(base_commit)" -- crates/hydrus-gui/ui | grep -q .; then slint_check; fi
    gui=0
    for c in "${crates[@]}"; do
      case " $gui_inputs " in *" $c "*) gui=1 ;; esac
    done
    [ $gui = 1 ] && build_ui
    lint "${crates[@]}"
    for c in "${crates[@]}"; do
      [ "$c" = hydrus-gui ] && continue
      cargo_ test -p "$c"
    done
    if [ $gui = 1 ]; then test_gui_crate; fi
    ;;
  *)
    sed -n '2,37p' "$0"
    exit 2
    ;;
esac
