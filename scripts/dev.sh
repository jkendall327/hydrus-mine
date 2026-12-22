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
#   scripts/dev.sh quick            diff, config, formatting and lightweight checks
#   scripts/dev.sh pre-push         quick + changed-crate Clippy and focused tests
#   scripts/dev.sh full             all workspace checks and tests, including GUI
#   scripts/dev.sh lint [CRATE...]  check formatting and strict Clippy (changed by default)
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
# Local commands default to DEV_UI=interpreted. DEV_UI=compiled opts into the
# release build. The explicit "ui" command always builds the compiled crates.
# The interpreted UI uses Slint at run time
# (generated/hydrus-gui-interpreted, hydrus-gui's `interpreted-ui` feature):
# the .slint files read by Slint's interpreter at run time behind wrappers with
# the generated types' names and methods, so there are no UI crates to build
# (seconds, not minutes, after a .slint edit) and the same Rust code and tests
# run on it. It is for this local loop: CI and releases use the compiled UI.
# The whole GUI suite is run one process per test module there, which is
# faster than one process (and was once needed for memory; see
# docs/rust/notes/interpreted-ui.md). HYDRUS_UI_LEAKS=1 names the windows
# that outlive their test.
#
# Environment: DEV_JOBS (default 4) is the Cargo job count. DEV_LANE names a
# GUI test lane (crates/hydrus-gui/tests/lane_<name>.rs) for `gui` and `lint`
# to use instead of the shared `gui` test binary, for agents sharing one
# checkout (see AGENTS.md, "Several agents at once").
set -euo pipefail
cd "$(dirname "$0")/.."

jobs=${DEV_JOBS:-4}
export DEV_UI=${DEV_UI:-interpreted}
case "${1:-}" in
  test|gui|model|pre-push|full)
    # The timestamp fixtures use UTC and daemon tests assert info-level logs.
    # Scope these defaults to the test process tree. Leave "run" untouched.
    export TZ=UTC
    unset RUST_LOG
    ;;
esac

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
case "$DEV_UI" in
  compiled) ui_flags=() ;;
  interpreted) ui_flags=(--no-default-features --features interpreted-ui) ;;
  *) echo "dev.sh: DEV_UI is 'compiled' or 'interpreted' (the default)" >&2; exit 2 ;;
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
  local bin logs
  bin=$(cargo_ test -p hydrus-gui "${ui_flags[@]}" --test "$gui_test" --no-run \
    --message-format=json-render-diagnostics | python3 -c '
import json, sys
for item in map(json.loads, sys.stdin):
    if item.get("executable") and item["target"]["name"] == sys.argv[1] and "test" in item["target"]["kind"]:
        print(item["executable"])
' "$gui_test")
  [ -x "$bin" ] || { echo "dev.sh: cannot find the GUI test binary" >&2; exit 1; }
  logs=target/gui-by-module
  rm -rf "$logs" && mkdir -p "$logs"
  logs=$(cd "$logs" && pwd)
  (cd crates/hydrus-gui && "$bin" --list --format terse) | sed -n 's/: test$//p' > "$logs/tests"
  [ -s "$logs/tests" ] || { echo "dev.sh: no GUI tests discovered" >&2; exit 1; }
  # Exit 255 tells xargs to stop scheduling modules on the first failure.
  sed 's/::.*//' "$logs/tests" | sort -u |
    (cd crates/hydrus-gui && CARGO_MANIFEST_DIR=$PWD BIN=$bin LOGS=$logs \
      xargs -P "$jobs" -I{} bash -c '
        mapfile -t tests < <(grep -E "^$1(::|$)" "$LOGS/tests")
        (( ${#tests[@]} )) || exit 255
        if ! "$BIN" --exact "${tests[@]}" > "$LOGS/$1.log" 2>&1; then
          echo "Failed GUI module $1 ($LOGS/$1.log)" >&2
          tail -50 "$LOGS/$1.log" >&2
          exit 255
        fi
      ' _ {})
  awk '/^test result: ok/ {passed += $4} END {print "GUI tests passed:", passed}' "$logs"/*.log
}

case "${1:-}" in
  slint) slint_check ;;
  ui) ui_flags=(); build_ui ;;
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
  quick|pre-push|full|lint|test)
    exec python3 scripts/validate.py "$@"
    ;;
  run)
    shift
    build_ui
    # (the client starts `hydrus serve`, the program beside it, for downloads,
    # subscriptions, folders and the Client API)
    cargo_ build -p hydrus-cli
    cargo_ run -p hydrus-gui "${ui_flags[@]}" -- "$@"
    ;;
  *)
    sed -n '2,37p' "$0"
    exit 2
    ;;
esac
