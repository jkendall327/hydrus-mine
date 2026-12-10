# What a web frontend would cost (2026-12-10)

The owner asked how much churn it would be to drop Slint and put a web
frontend (a browser tab, Electron or Tauri) on the Rust core. This note keeps
the answer. Nothing here is decided; `DECISIONS.md` already says a web UI is
likely to be built on the daemon after parity.

Counts are from `wc` and `grep` on `master` at 2494d05. Fractions marked
"estimate" come from sampling about ten files, not from measurement.

## Why it was asked, and what changed

Development stalled on build cost: the UI was 103 MB of generated Rust in six
crates, ~11 minutes to build and ~5 minutes after a `main.slint` edit. The
interpreted UI (`interpreted-ui.md`) takes that to seconds without changing
`hydrus-gui` or its tests. So a web frontend is no longer needed to make the
project workable; it is a choice about the product.

## What is already there

- **The daemon runs headless.** `hydrus serve` owns downloads, subscriptions,
  watchers, import and export folders, maintenance and the Client API. The
  GUI is a second process on the same store; it starts the daemon when none
  runs.
- **The Client API port** (`crates/hydrus-api`, axum) has 75 of the
  reference's 76 endpoints (`/manage_pages/new_page` is missing), tested
  against recordings of the reference. Files and thumbnails are served with
  `Range`, which is what `<video>` needs.
- **The store** is `Send + Sync` behind an `Arc`, with one writer thread and
  a reader pool; `hydrus-api` already calls it from async handlers through
  `spawn_blocking`.
- **The GUI is nearly whole**: 1,189 of 1,205 in-scope leaves are tagged. A
  rewrite replaces finished work, not a half-built one.

## What is not there

- The Client API covers roughly a quarter of the GUI's screens (estimate):
  search, metadata, tags, URLs, notes, ratings, relationships, popups, pages
  read-only. It has nothing for writing options, subscriptions and the
  downloader editors, import and export folders, editing services, the
  duplicate filter's session, or database maintenance.
- There is no push channel. The daemon and the GUI tell each other things by
  writing to the store and polling revisions.
- Formats a browser does not play: avi, wmv, flv, mpeg, realvideo; mkv and
  mov only sometimes; tiff, qoi, psd and the other image-project types (their
  thumbnails are fine); wma, tta, wavpack. Today libmpv plays all of them.

## The GUI side, by size

| Part | Lines | What it is |
|---|---|---|
| `crates/hydrus-gui/ui/*.slint` | 29,805 | 145 files, 127 windows; 3,361 properties and 2,025 callbacks; mostly layout, little logic |
| `crates/hydrus-gui/src` | 119,831 | the windows' Rust: about 45% setting and reading Slint properties, 35% orchestration written against Slint types, 12-15% platform (winit, tray, clipboard, drops, mpv, thumbnail painting), 10% toolkit-free (estimates) |
| `crates/hydrus-gui/tests` | 198,999 | 1,509 tests, 1,574 leaf tags; 12,903 `invoke_*` and 8,539 `get_*` calls; about 50 files send real input through `widgets::` and 127 touch window events |
| `crates/hydrus-gui-model/src` | 71,117 | no Slint: editors and view logic over the store, tested against the recordings. 2,297 `pub fn`, almost no serde |
| `crates/hydrus-gui-model/tests` | 43,934 | 598 tests, 90 leaf tags |

## Three places to cut

### 1. A browsing client on the Client API alone

No backend work. Search, thumbnails, viewing, tagging, URLs. This is what the
third-party clients do (Hydrus Web, hydrui), and since the port is tested
against the reference's responses they may run against `hydrus serve` as they
are. Nobody has tried that here; it is the cheapest look at "hydrus in a
browser". It is not a replacement for the desktop client: no options,
downloaders, subscriptions, folders or duplicate filter.

### 2. A new REST API for everything, and a frontend written to it

The frontend then holds each dialog's state and steps in TypeScript, which
duplicates what `hydrus-gui-model` does and what its recordings prove.
Estimate: 200-230K of the ~460K GUI-side lines rewritten (about 70%), most of
the 199K lines of GUI tests among them, and 1,574 leaf tags to prove again.
The largest churn and the least reuse.

### 3. Keep the Rust windows, replace only what draws them

The Rust side talks to a Slint window through properties it sets and reads
and callbacks it handles: `window.set_rows(..)`, `window.on_entered(..)`,
`window.get_input()`. That is already a view-state and actions protocol. The
interpreted UI shows the seam is real: its build script swaps what is behind
those methods (generated wrappers of the same names over another backend) and
`hydrus-gui` and 1,519 of its 1,521 tests neither change nor notice.

A web bridge would be the same wrappers over a property store mirrored to the
browser on a WebSocket: a property set in Rust is sent to the page, a
callback fired in the page is invoked in Rust. Then:

- **Kept**: `hydrus-gui-model`, most of `hydrus-gui/src` (all but the
  platform part), and the tests that drive windows through their accessors.
- **Rewritten**: the 30K lines of `.slint` as web views (127 windows); the
  15-18K of platform code, most of it replaced by what a browser does; the
  tests that send real input or measure layout (roughly 130-180 of 405
  files), as Playwright tests.
- **New**: the bridge (a generator like the interpreted UI's, the sync
  protocol, a server), and URLs in place of the image buffers pushed to Slint
  today.

This has not been built. What could go wrong: models need their changes
carried across (a `VecModel` row edited in place); Rust reads some properties
the UI itself changes (a text box's text), so the page must send those
eagerly; many top-level windows become panels or modals in one page; the
`slint` crate stays as a library of types (`SharedString`, `ModelRc`,
`Timer`) until those are replaced, which is cheap to compile (the cost was
the generated code, not the library).

## What a browser costs and gives

- **Video and audio**: the formats above need the server to remux or
  transcode with ffmpeg, or an external player. Tauri on Linux is WebKitGTK,
  the weakest for this; a browser tab or Electron (Chromium) is safer.
- **Desktop behaviour**: the tray, saved window frames and positions, global
  shortcuts and drag-out either change shape or go out of scope. "Feels as
  hydrus does" becomes a looser target.
- **Gains**: frontend rebuilds in a second with hot reload; use from another
  machine or a phone; GPU compositing and native image and video decoding
  where Slint's software renderer draws on the CPU; Playwright for real-input
  tests and screenshots; Windows and macOS for free.

## Recommendation

1. Use the interpreted UI for the local loop and keep the Slint client: it
   removes the cause of the stall for almost nothing.
2. Decide on a web frontend for what it gives (remote access, media
   playback, the look), not as a way out of the build.
3. If it is wanted: try cut 1 first, as it costs an afternoon; build parity
   through cut 3, not cut 2, so that the model, the recordings and most of
   the tests carry over. The whole port, Slint client included, took agents
   about five weeks (2026-09-29 to 2026-11-04) with none of that in place;
   the view layer alone, with it in place, should be well under that. That
   is a guess.
