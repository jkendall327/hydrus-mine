# Menu triage

Open [index.html](index.html) in a browser. The page runs offline. It uses
a snapshot of the Rust menus and never opens your library or changes the
desktop client.

- Choose **Keep** (K), **Remove** (R) or **Later** (L). Auto-advance finds
  the next unreviewed item, wrapping around to catch skipped entries.
  **Skip** (S) leaves the entry undecided. Use the arrows to look back.
- Type **N** to add notes and **Esc** to leave the notes field. Notes save
  even when you leave an item undecided.
- Use **…** beside the menu path to decide the remaining entries in a submenu
  or any parent menu. Existing decisions and notes survive. **Undo** (Z)
  reverses the last decision, including a batch, during this visit.
- Click a count below the progress bar to review that set. Click it again
  to return to the full queue. Use **/** to find an entry by name or path.
- Decisions, notes and your place save in this browser. Browser storage can
  be cleared, and moving the HTML file can give it a new storage area.
  Use **Export decisions** to back up your work or share it for planning.
  **Import** previews the number of matching records before merging.
- If another tab saves progress, this tab pauses saving and shows a warning.
  Export any unsaved work before reloading to pick up the latest decisions.

## Using the results

The exported JSON records the menu path as an array of labels, the native
command family, item kind, choice and notes. A null choice means notes only.
Missing records are undecided. Repeated actions in different menus have
independent decisions. Before removing a feature, check other paths, shortcuts,
background jobs and API callers that share it. A Remove vote applies to that
entry. Bulk decisions expand to individual votes.

The path identifies a review across catalogue reorderings. Renamed or retired
paths stay in the export without counting towards current progress.

## Updating the catalogue

The Rust example walks the native menu bar with advanced mode, tray support,
pending uploads, history, folders, sessions and hidden backup actions enabled.
It also builds representative context menus for tabs, thumbnails, the viewer,
search, tags, gallery downloaders and watchers. Names, counts and states are
examples from synthetic data and the basic test fixture. Some actions are
unavailable in the client. Separators, per-file details and some conditional
or window-specific popups are omitted.

From the repository root, regenerate after menu changes with

```sh
mkdir -p target
cargo run --locked -p hydrus-gui --no-default-features --features interpreted-ui \
  --example menu_triage > target/menu-triage.js &&
  cp target/menu-triage.js tools/menu-triage/menus.js
```

Run `node tools/menu-triage/test.cjs` with Playwright and Chromium available
to check the review flow in an isolated browser. Set `CHROMIUM` to use a
system browser executable.
