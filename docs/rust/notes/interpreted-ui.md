# The interpreted UI (2026-12-10)

`scripts/dev.sh` defaults to building `hydrus-gui` on Slint's
interpreter instead of the six generated UI crates. It exists because the
compiled UI made the local loop too slow to work in: a `.slint` edit cost 2-6
minutes and several gigabytes before any test ran. It is for writing and
iterating. CI, releases and the default build still use the compiled UI.

Measured on a 4-core, 16 GB cloud container, Slint 1.18.1.

## What it costs and saves

| | Compiled UI | Interpreted UI |
|---|---|---|
| Generated Rust | 102.6 MB in six crates | 4.0 MB of wrappers in one |
| UI build from nothing | ~10 min (core 400 s with dependencies, then 38-55 s for each of five) | ~15 s, after ~87 s once for the interpreter's dependencies |
| Peak memory of a UI crate's rustc | 4.7 GB (core) | not measured (4 MB of Rust) |
| After editing a test file | 12 s | 10 s |
| After editing `hydrus-gui/src` | 18 s | 17 s |
| After editing a dialog's `.slint` | 137 s | 27 s |
| After editing `main.slint` | 272 s + 20 s | 27 s |
| GUI test binary | 754 MB | 506 MB |
| Desktop binary (debug) | 584 MB | 331 MB |
| Whole GUI suite (1,521 tests) | 550 s in one process | 798 s, one process per module (985 s and 5.1 GB in one) |
| Desktop client's memory after start | 155 MB | 229 MB (331 MB with options open) |

The suite's result is the same on both: 1,520 pass, and
`emoji_fonts::outline_fox_is_selected_without_replacing_platform_text_fallbacks`
fails in a cloud container on either.

In the running client, measured under Xvfb: `main.slint` compiles in 0.44-0.53 s
at start, and a dialog compiles the first time it opens (options 0.30-0.33 s,
about 0.12 s, the session dialog 0.14 s). Opening the same dialog again
compiles nothing: three opens of options, one compile.

## How it works

Slint's compiler has a second Rust generator, used by its live preview
(`SLINT_LIVE_PREVIEW=1` in a build script). Instead of the UI as Rust it
writes thin typed wrappers, with the same type names and the same
`get_`/`set_`/`on_`/`invoke_` methods, globals, structs and enums as the
normal output, over a component the interpreter builds at run time. That is
why `hydrus-gui`'s Rust and its tests compile on it unchanged.

Stock, those wrappers are unusable here: each window made recompiles the whole
entry file (1.6 s for the whole UI) and starts a file watcher. One test took
6.85 s where it takes 0.29 s compiled. So
`generated/hydrus-gui-interpreted/build.rs` rewrites the generated code to
call `crate::live` (`src/live.rs`) instead of Slint's live-preview module:

- **One entry file per window.** The build script reads the `export { .. }
  from` lists of `main.slint` and the `*_group.slint` files and writes
  `OUT_DIR/windows/<Name>.slint` for each, so a window compiles only its own
  file and what that imports. Each entry also exports every `export global`
  in `ui/` (the interpreter reaches only globals its entry file exports).
- **Compiled once per thread.** `live.rs` keeps each compiled file in a
  thread-local map; a second window of the same kind is created from the
  cached definition in 0.25-10 ms. Definitions are not `Send`, so the cache is
  per thread: the client has one UI thread and compiles each file once per
  run; libtest gives every test its own thread, so each test compiles what it
  opens.
- **A window handle is the interpreter's own strong handle** (`live::Handle`),
  not the `Rc<RefCell<..>>` the stock wrappers hold, so a shown window stays
  alive and `as_weak().upgrade()` works as it does compiled.
- **Model properties read back the same model.** The interpreter wraps a
  model set from `.slint` anew on every read; `live::read` caches the typed
  model per window and property while the source is unchanged, so two reads
  compare equal as they do compiled.

`hydrus-gui-ui` (the facade) has two features: `compiled` (default) re-exports
the six crates, `interpreted` re-exports `hydrus-gui-interpreted`. `hydrus-gui`
passes them on as `compiled-ui` and `interpreted-ui`. `dev.sh` adds
`--no-default-features --features interpreted-ui` when `DEV_UI=interpreted`
(the local default). `DEV_UI=compiled` selects the compiled UI. The explicit
`dev.sh ui` command always builds the generated crates for CI and local use.

The crate is not named `hydrus-gui-ui-*` because `dev.sh`, `rust.yml` and
`release.yml` build every `generated/hydrus-gui-ui-*` directory by name.
`.config/hakari.toml` leaves it out of the workspace-hack's feature
unification, or the interpreter would become a dependency of every crate.
The workspace-hack did gain Slint's compiler as a build dependency: with the
compiled crates optional, hakari sees it built with two feature sets.

## Limits

- **Paths.** The build bakes in absolute paths to `crates/hydrus-gui/ui/`. A
  binary built on it runs only beside this checkout.
- **Not what ships.** It does not prove the compiled crates build: a new
  window missing from a group file, or a library root holding what module
  builds do not allow, shows only in `dev.sh slint` and the compiled build.
- **Errors.** A `.slint` error still fails the build (the build script
  compiles the whole UI to make the wrappers), with Slint's diagnostics.
- **Memory.** A window costs far more than compiled; see below.
- **No live reload.** The interpreter could reload a `.slint` file in the
  running client; this does not, because the wrappers' types are fixed at
  build time. A window whose properties and callbacks are unchanged could be
  reloaded; that is not built.

## Memory in the test suite

Compiled, a window is code in the binary. Interpreted, a window holds its
file's compiled definition: 140-170 MB of heap for `main.slint`, less for a
dialog. A test that opens the main window and a few dialogs holds 150-330 MB
while it runs; one that sweeps through every dialog holds over 1 GB.

Run in one process, the suite used to be killed at 13.9 GB. Where that went
(2026-12-11, measured with glibc's `malloc_info` sampled from inside the
process):

- **About 80%: memory the tests had already freed, kept by glibc's
  allocator.** Not a leak. glibc gives each thread an arena (up to eight a
  core: 32 here), keeps what a thread frees in its arena for reuse, and gives
  an arena's memory back to the system only from its top. libtest runs every
  test on a new thread, which takes over an arena an earlier one left, so each
  arena settles at the size of the largest test that used it. At 10.2 GB of
  process memory, 8.2 GB was free inside the allocator and 2.0 GB in use; the
  arenas held 200-800 MB each, nearly all of it free. Compiled, the same
  happens with tests that hold tens of megabytes, and nobody notices.
  **Fixed**: when a thread that compiled UI files ends, `live.rs` drops them
  and calls `malloc_trim`, which returns the free pages of every arena. The
  whole suite in one process then passes at a peak of 5.1 GB (985 s).
- **About 2 GB by the end: windows that tests leave alive** (below).
- **Up to 4.4 GB at a time, briefly: what the running tests hold**, four at
  once, when the dialog sweeps are among them. That is the interpreter's
  price and goes away when they end.

A heap profile (heaptrack) of 40 tests run one after another agrees: the heap
climbs to 150-330 MB in each test and falls back to 2-3 MB when its thread
ends, with 3 MB left at exit. Nothing leaks in the interpreter or the
wrappers.

`MALLOC_ARENA_MAX` is not a way out: with 1, the test threads and their
workers queue on one lock, and the suite had run about 250 tests in ten
minutes when it was stopped.

### Windows that outlive their test

A window whose callback holds a strong handle to itself (or to its parent, or
to the slot that holds it) is never dropped; compiled that loses the window's
own state, interpreted it keeps the definition too, and the main window's if
it holds that. `HYDRUS_UI_LEAKS=1` prints, at the end of each test, the
windows made on its thread that are still alive.

Over the suite 27 tests left one. The client's own cycles among them are fixed:
the locations window, its granularity window and their questions and editors
held the slots that hold them; the access key list and its permissions editor
held review services' slots; a tag filter editor held its owner's slot. Each
now holds what holds it weakly. Thirteen tests still leave windows, and in
each the test, not the client, keeps them:

| Window | Tests | Why |
|---|---|---|
| `FormulaWindow`, `ParserEditWindow`, `ParserListWindow`, `SimpleFormulaeWindow` | 6 | the test owns the editor's slots and ends with the editor open; the client's owners cancel their children as they close, and the binding's teardown retires the slots (`bound_teardown`) |
| `MainWindow` | 6 (`shell_popups`) | the test forgets the headless collector, so the shown main window is never hidden |
| `ChoiceButtonsWindow` | 1 (`duplicates_lane_page`) | `let Opened { ui, bound, .. }` drops the collector at once, so the messages left shown are never hidden |

Memory in use between tests rises from 0.4 GB to 2.2 GB over the suite, in
steps where these tests run (the largest at `shell_popups`, six main
windows).

### One process or one per module

`dev.sh gui` (no filter) and `dev.sh full` run the GUI binary one process
per test module on the interpreted UI, four at a time, with each module's
output in `target/gui-by-module/`. That was needed for memory and no longer
is; it stays because it is faster (798 s against 985 s in one process). A
filtered run (`dev.sh gui manage_urls::`) is one process, and so is
`cargo test` called directly, which now works.

## What was tried and dropped

(An option not tried: making the compiled UI itself smaller by sharing more
between windows, in `slint-component-reuse.md`.)

- **Slint's live preview as shipped**: over 20 times slower per test (above).
- **Compiling the whole UI once per thread** instead of a file per window:
  1.6 s per test thread, and killed for memory after 158 tests.
- **Slint 1.19.1**: its generated Rust is larger, not smaller (about 0.85 to
  1.00 MB for `about.slint`, 7.12 to 7.97 MB for `options.slint`), and
  `main.slint` does not compile on it as it stands (`focus()` on elements it
  no longer takes as focusable). Not a way to cheaper builds.
