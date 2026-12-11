# Deliberate differences from the reference implementation

hydrus-rs matches the reference implementation's observable behaviour except
where listed here. Each entry says what differs, why, and how it is checked.
Add to this file in the same change that introduces a difference.

## Search predicate parsing (`hydrus-search`)

Checked by `crates/hydrus-search/tests/reference_parity.rs` against
`oracle/fixtures/system_predicates.json`: the first six differences are named
outcomes in that test, each verified specifically rather than just tolerated.
The last three are covered by the crate's unit tests.

- **Time values use a documented grammar instead of `dateparser`.** Dates are
  `YYYY-MM-DD` (or `/`, `.`) with an optional `HH:MM[:SS]`; ages are
  `<n> <unit>` terms with an optional `ago`, or `yesterday`. Natural language
  ("today", "last week", "4 march 2020"), day/month-first dates, fractions,
  number words, future times and the junk `dateparser` happens to accept are
  rejected. The test lists every such corpus input.
- **Ages stay ages.** The reference treats a value without the words
  year/month/day/hour/second/ago (e.g. `2 weeks`, `30 minutes`, `1d`) as a
  wall-clock date fixed at parse time, which inverts `<`/`>` ("imported
  before two weeks ago" for `< 2 weeks`). We keep it an age; the test checks
  that it denotes the same instant at the oracle's pinned "now". "The day
  of"/"the month of" an age is refused.
- **Ages keep calendar units and sub-hour precision.** The reference converts
  years and months to days at parse time and rounds to whole hours; we keep
  `CalendarDelta { years, months, days, hours, minutes, seconds }` and apply
  it when the search runs.
- **Hash lengths are checked.** `system:hash` and `system:similar to` reject a
  hash whose length does not fit its hash type (the reference accepts any
  length and matches nothing).
- **Case is preserved for URL regexes, exact URLs and note names**, which are
  matched case-sensitively; the reference lowercases them, so mixed-case
  values never match (its code to prevent this is unreachable).
- **Numbers must fit in 64 bits** (Python integers are unbounded).
- **An empty tag in `system:has tag` is an error** rather than a search for
  the literal tag `invalid tag`.
- **The Client API `tags` parameter must be a JSON list.** The reference
  iterates a string character by character.
- **Advanced tag statuses are a set**, so a status named twice is stored once.

## Search execution (`hydrus-search::exec`)

Checked by the conformance runner: the recorded steps are listed, with these
reasons, in `crates/hydrus-api/tests/known_differences.toml`, and the runner
fails if one starts matching.

- **Every sort the Client API accepts is applied.** The reference accepts
  sorting by number of tags and by has-audio, then returns the files
  unsorted (its database only applies a fixed list of "simple" sorts).
- **`system:tag as number` with `≈` needs one tag in range.** The reference
  tests "above the lower bound" and "below the upper bound" separately, so a
  file tagged `page:5` and `page:20` matches `page ≈ 10`.
- **"Deleted" in `system:has tag with status` means deleted** for display
  tags too; the reference searches pending tags instead.
- **A saved search's URL class predicate uses the client's class of that
  name as it is now** (found case-folded, as a typed search finds it); the
  reference tests the copy of the class saved with the search. If no class
  has that name any more, the search fails ("Did not find URL Class
  called ..."), where the reference would still use its copy.

Searches by URL class are checked by
`crates/hydrus-api/tests/url_class_search.rs` on
`oracle/fixtures/url_class_search.json`: URL classes on a domain with and
without its subdomains, a domain regex, query parameters in another order
and a name that only matches case-folded, searched through the Client API
and tested in memory.

## Media (`hydrus-media`)

- **Values from ffmpeg depend on your ffmpeg.** Video and audio (frames,
  durations) and PSDs are read through ffmpeg, as hydrus reads them, and
  different ffmpeg versions and builds give slightly different thumbnails
  and durations, for hydrus too. The parity tests compare these values
  with the ffmpeg the fixtures were recorded with (Ubuntu 24.04's 6.1, on
  x86-64); anywhere else they only report them.
- **AVIF, HEIF and JPEG XL images are decoded by ffmpeg** rather than the
  Python libraries hydrus uses, so their pixels can differ slightly, and
  what works depends on the ffmpeg: 6.1 can't read HEIF images at all
  (they get the default thumbnail) and drops AVIF transparency. Newer
  ffmpeg (9 at least) reads both, and gives an image's transparency as a
  separate stream, which we merge back. XMP inside AVIF and HEIF images
  isn't looked for yet, so those files don't get the XMP flag at import.

## File lifecycle (`hydrus-store::content`)

Checked by the property tests in `crates/hydrus-store/src/content/tests.rs`
(the umbrella domains always equal their definitions) and by the Client API
conformance runner, which skips exactly the recorded fields listed in
`crates/hydrus-api/tests/known_differences.toml`.

- **"Deleted from anywhere" is always the union of deletion records.**
  Deleting a file from a domain it isn't in (a pre-emptive delete, which
  blocks a future import) records the deletion; the reference then leaves the
  file out of its combined deleted domain until a full resync. We add it
  straight away.
- **File metadata reflects the database, not a stale cache.** The reference
  serves file metadata from an in-memory cache that some writes update
  incompletely until the next restart: purging a file from local storage
  archives it but the cache has no archive time, and clearing a deletion
  record leaves the cache reporting the combined-local-media deletion and
  "deleted from anywhere" membership that the database no longer has. We
  have no such cache and report what the reference reports after a restart.
- **Automatic maintenance has an explicit activity source.** GUI trash and
  deferred-delete passes sample the owned live idle monitor; the daemon has
  no GUI activity and is classified as normal time. Both consumers honor the
  saved normal-time flags (default on). Broader system-busy and scheduling
  parity remains separate from these finite gates.

## Duplicates (`hydrus-store::duplicates`)

Relationship bookkeeping is checked by the random `relationships_random_*`
conformance scenarios; metadata merges by `crates/hydrus-api/tests/duplicate_merges.rs`
against the reference's *database* after each decision
(`oracle/fixtures/duplicate_merges.json`), because its API answers after
merges come from the in-memory cache described below.

- **Several pairs in one request are decided in order.** The reference
  computes every pair's metadata merge in `set_file_relationships` from the
  files as they were before the request. A later pair can then undo an
  earlier one: seen with A better than B, then B better than C, where the
  first pair moves B's tags to A and the second doesn't re-add to B the tags
  C had in common with B's *old* tags, so those tags are lost from every
  file. We apply each pair's merge to the state the previous pairs left.
- **Metadata after a merge is read from the database.** After merges the
  reference's in-memory media cache can show deletion records its database
  doesn't hold (seen: a deleted parent tag on the better file) until a
  restart. We report the database, as it does after a restart.
- **`king_is_on_file_domain` and `king_is_local` describe the king.** The
  reference computes them from the file asked about, so a trashed file whose
  king isn't trashed reports its own state. We report the king's, as the
  Client API documentation says.
- **The potential pairs count is never stale.** The reference caches, per
  file domain, which potential pairs are visible; the cache misses pairs that
  come into view later (e.g. when a trashed king is replaced with one in the
  domain) until a restart. We count from the database.
- **A group whose king is out of view is shown by its lowest-id member.** When
  a duplicate group's king isn't in the searched domain, the reference shows
  a random member in its place; we show the member with the lowest file id,
  so answers are repeatable. (The oracle pins the reference's choice the same
  way when recording.)
- **Deleted and petitioned tags are shown as stored.** Not a difference, but
  easy to get wrong: siblings and parents only apply to a file's current and
  pending tags; its "display" deleted and petitioned tags are its storage ones.

## Similar files and potential duplicates

Checked by `crates/hydrus-import/tests/similar_files.rs` on
`oracle/fixtures/similar_files.json` (the reference searching generated
near-duplicates at distance 2 and then 4) and by the fixture database's own
search.

- **No tree in the database.** The reference keeps a VP-tree of perceptual
  hashes in its database and rebalances it in the background; we index the
  hashes in memory when a search runs. Which hashes are within a distance
  doesn't depend on the index, so the same pairs are found.
- **The search runs whenever it has work, if either of the reference's
  "search during active/idle time" options is on.** Without a GUI there is
  no idle time to wait for; the search is fast enough not to need it.
- **When one search finds two files of the same duplicate group at different
  distances, the pair gets the smaller.** The reference records whichever
  its tree walk reached first.

## The client and the daemon (`hydrus-gui`, `hydrus serve`)

- **The work runs in a separate process.** Downloads, subscriptions,
  import and export folders, maintenance and the Client API run in `hydrus
  serve`, which the client starts while none runs (DECISIONS.md,
  2026-10-01). So a daemon started on its own runs on after the client
  closes; the client's own one gets 20 seconds to finish what it is doing
  before it is killed (the reference waits for its jobs as it closes).
  `crates/hydrus-gui/src/daemon.rs` and `crates/hydrus-cli/tests/serve.rs`
  check the starting and stopping.
- **`/manage_pages` answers from the store**, where the client keeps its
  pages (the last session, the page shown and each page's files and
  selection) as they change, within half a second; what the endpoints ask
  of a page (focusing it, adding files, refreshing it) the client does the
  next time it looks, after the answer. With the client closed they answer
  from the session it will open with: added files join it, a focused page
  is the one it opens on, and refreshing waits until the page is open
  again. The recorded `pages` scenario (`oracle/recordings/pages.json`)
  replays in `crates/hydrus-api/tests/conformance.rs` (with the client
  closed), and `crates/hydrus-api/tests/pages.rs` and the session test in
  `crates/hydrus-gui/tests/gui/session.rs` cover the rest.
  `get_page_info` describes a URL, gallery, watcher or local import
  page's importers as
  the reference does, but each search's and watcher's key
  (`gallery_key`, `watcher_key`, `highlight`) is its queue's number
  written as 64 hex digits, where the reference makes random ones.
- **Page keys last.** The reference makes new keys for its pages (and its
  top notebook) each time it starts; ours are kept with the session, so a
  tool can keep one.
- **Refreshing a page of pages refreshes the pages in it.** The
  reference fails with a server error (notebooks have no `RefreshQuery`).
- **The client opens on the page it showed last**, or the one
  `focus_page` asked for while it was closed. The reference opens each
  notebook on its first page.
- **`/add_urls/add_url` can answer up to about half a second before
  `/manage_pages` shows a new page for it.** The daemon makes the page's
  queue and starts on the URL at once; the open client takes the queue up
  as a page on its next pass (twice a second), as the reference's call
  makes the page before it answers.
- **URL queues an older hydrus-rs made for `/add_urls/add_url` with the
  caller's `destination_page_key`, before any page had that key, are left
  alone.** They had no page then and no page takes them up now (the store
  cannot tell them from a saved session's queues), so they go on downloading
  but show nowhere; later calls go to a page as the reference chooses one.
- **A page's selected files are listed in the page's order**
  (`hash_ids_selected`); the reference's order is its selection set's.
- **A page's state is always "normal"** (`page_state` 0): our searches
  finish before the page is shown again, so it is never seen searching.
- **One client at a time on a store**, as the reference allows one client
  on its database; a second says the store is already open.
- **Text inputs that take pasted lines refuse to grow one too wide to draw.**
  Slint 1.18.1's software renderer draws a text input's selection as one
  rectangle the width of the selected text and casts it to 16-bit device
  pixels, panicking past 32767: selecting all of a ~4800-character URL
  pasted into the search box crashed the client (upstream, `fill_rectangle`
  in i-slint-renderer-software; the report is drafted in PR #280). So an
  edit, typed or pasted, that would leave the line wider than 26000 device
  pixels and longer than it was is undone, and the input says "too long to
  enter here"; nothing is cut, and nothing is sent until the line fits. At
  the default font that is about 4000 characters of a URL at 100%, 2000 at
  200% and 1300 at 300%; a cap by characters safe for the widest glyphs
  found in common fonts (Inter's arrows, ~2.7em) would refuse realistic
  URLs. The 6767 device pixels left under the limit cover a measurement
  that differs from what the input draws. A line already over the cap (put
  there by the program, or grown past it when the window moved to a higher
  scale factor) can be shortened, and the input says it is too long while
  it is. The reference takes any length. The cap (`ui/text_cap.slint`) is
  on the search, OR and tag inputs (`WriteTagLineEdit`: the main search
  box, manage tags and the other tag entry boxes), which also draw no
  selection rectangle for a line over the cap, and on the URL, query and
  pattern inputs (`CappedLineEdit`): the URL import, simple downloader,
  watcher and gallery boxes; manage URLs; the parser editor's fetch, test
  and referral URLs; the formula editor's fetch URL, substitution phrase and
  static text; the downloader definitions window's "test a URL"; the
  filename tagging example path, regex and rule regex; and the debug fetch
  URL. Other plain `LineEdit`s are not capped and remain exposed, and so
  does a `CappedLineEdit` holding a line over the cap if it is selected
  (its std `LineEdit` takes no selection colour). `long_text_selection.rs`
  checks the refusal typed and pasted, the notice, the limits at each scale
  factor, that a 2000-character URL is sent whole, and shortening a line
  over the cap. Thumbnail tag banners, which crashed the same way, are
  fixed: their boxes are bounded (`thumbnail_banner_width.rs`).

## Pages (`hydrus-gui`)

- **A few lists keep their own selection code** rather than the shared
  `ListSelection` (which follows Qt, `oracle/record_list_selection.py`): the
  favourites manager, the siblings/parents list, the options' namespace
  colours and the write autocomplete lists. There a shift-click after a
  ctrl-click makes a fresh range from the anchor, where Qt keeps the rows
  selected before the ctrl-click.
- **Replayed only by the model, not through the window:** Manage Times'
  "many files" case (over 100 files asks before applying; the test fixture
  has 36 files) and whether the date-time editor's value is a change (the
  window does not show it).
- **Closing the last page** (Ctrl+W or a middle click on the only tab)
  leaves the reference's main notebook empty; hydrus-rs's top notebook
  always holds a page, so a new search page ("files") takes its place
  (`oracle/record_page_close.py`, the last step; #183). So the Pages > weight
  report of a client with no other page says "1 pages open" where the reference's
  says "0 pages open" (the replay in `pages_menu_info.rs` edits the recorded
  count to match, for that one page). **hydrus-rs always
  keeps at least one page.** Allowing an empty top-level notebook is a
  refactor of the main window's current-page type (owner, 2026-10-14: its
  own issue, for a later wave), not a slice.
- **Active predicate editing** (`audit-options-search-active-edit`):
  represented system values and simple tags/namespaces/wildcards are edited
  together, with one atomic Apply and separate supplied values for repeated
  system families; immutable terms are preserved and invertible terms have
  flip buttons. An OR among them is a row of the mixed dialog with an "edit
  OR…" button opening the OR editor on its terms (whose result takes the
  row's place on Apply), where the reference embeds the OR's autocomplete
  in the dialog; the dialog is "edit OR predicate" when that OR is its one
  editable term, as the reference names it
  (`oracle/record_active_predicate_selection.py`). After an edit the list
  selects what the edit made and keeps the selected rows that remain; an
  entered predicate that replaces a selected one it excludes becomes the only
  one selected, as the reference's list does (the same recording). The whole
  right-click menu is the reference's, inherited tag-list entries included
  (`oracle/record_active_predicate_menu.py`); "select files with" does
  nothing there, as in the reference, and regenerate tag display is
  checked by its question and by the counts it repairs. Single system editors
  keep their existing per-panel OK/star topology. Per-predicate
  pages open in native list order; Qt iterates its selected-term set. A page
  transition cancels the child rather than retaining a modal editor behind a
  switched page. The list's own keys are Return and Delete; arrow keys do not
  move through it.
- **Favourite search autocomplete shares the native page's suggestion model**,
  including blank system predicate editors, and has editable file/tag domains,
  current/pending tags, sort and collection controls, and the paste, star
  (favourites to load) and empty-search buttons beside the box
  (`oracle/record_favourite_editor_buttons.py`; the reference's autocomplete has
  no cog), the results/favourites/children tabs and explicit OR construction
  (shift+enter, the OR and advanced buttons, rewind, cancel, escape;
  `oracle/record_favourite_editor_tabs_or.py`). The OR and advanced editors
  are the page's, recorded for the page (`read_or_editors.json`); the
  editor's OR button is recorded with that dialog answered by a script. It
  lacks the cancel-search and lock-search buttons (the reference's editor hides lock; cancel shows only
  while a search runs). Paste with no text on the clipboard shows a message
  inline where the reference shows a dialog. Multiple/deleted location selection and
  overwrite/delete questions appear inside the owner window. The list sorts
  names casefolded as lowercase (Python's casefold differs for a few letters,
  such as "ß", which we fold to "ss" as it does).
  Typed text and double-clicks in the favourite editor are compared with the
  reference's (`oracle/record_favourite_predicates.py`, which waits for the
  reference's result list to catch up with the text and finish loading before
  pressing Return, as a user who pauses does): Return enters the list's
  highlighted first result, so a tag that exists enters as itself (or the best
  match for a partial one), a wildcard such as "sam*" enters the wildcard (put
  at the top of the list, as `InsertOtherPredicatesForRead` does, in the page's
  list too), a system predicate such as "system:limit = 64" enters itself, and
  text with no result ("system:" that is no predicate, a tag the database does
  not have) enters nothing and stays in the box without a message. The first
  result and the highlight are compared with the recording. The native list is never behind the text, so
  Return always enters the highlighted result, as the reference does once its
  list has caught up; the reference's threaded search has a window, before
  its list catches up, where Return enters the text as typed, which hydrus-rs
  has no counterpart for. The rows as drawn (counts included), keys
  in the tabs (Up and Down wrap round, Home, End, Page Up and Page Down; Page
  Up and Down move by the "autocomplete rows" setting where the reference
  moves by the rows its list shows), and the advanced OR dialog are compared
  with `oracle/record_favourite_editor_rows.py`. The page's own result list
  still stops at its ends where the reference wraps round. A bare "*" lists nothing here as with the default options,
  but the other fetch-all settings are not consulted, and the second wildcard
  (`*:x*`) the reference adds when unnamespaced searches give any-namespace
  wildcards is not listed (unrecorded). On the main page, Return with a tag the
  database does not have and nothing highlighted still enters the typed text
  (`chosen()`'s fallback in `page.rs`), where the reference enters nothing; the
  favourite editor enters nothing.

- **Dimensions preset verification** separately tracks nine historical first-pass
  controls. The new Qt recording activates actual buttons through the real modal
  consumer, records ordered outputs/live recent history and cancellation, and
  captures the dialog. Qt activation is a control signal, not physical pointer
  input. Native regressions use measured pointer targets and check durable recent
  history, cancellation and retired-owner guards. Page/history comparisons prove
  membership, not ordering parity. Guard tests invoke callbacks; only preset
  activation dispatches physical pointer events. Editable dimension operators,
  tolerance/operand fields and broader layout remain outside this slice; the
  existing overlap in editable width/height unit text is not promoted by preset
  verification. Full Linux execution and independent native render review passed
  for exactly nine historical leaves, with zero additional implementation credit.
  Evidence (checkpoint `dimensions-e00ddab70`, in git history before 2026-10-08).

- **The URL class panel of "system:urls"**, with no URL class that goes with
  files, makes no predicate when accepted; the reference's panel raises an
  error there (its class choice has no value).
- **System predicate editors type dates** ("2011-06-04", and "13:05") where
  the reference's have a calendar and a time box. Viewing-time predicates
  now preserve the millisecond fields through creation, reference import,
  recent predicates and database searches, including the reference's
  floating-point truncation at the query boundary. The free-text parser
  continues to accept whole-second viewtime intervals. Legacy viewtimes
  with submillisecond precision round to the nearest millisecond; exact
  arbitrary-float import parity remains unfinished. A file size in
  terabytes, which the reference's editor offers
  but can't write out ("error:cannot render this predicate"), is written
  "200TB"; neither parser takes "TB". File-size comparisons now use five
  radio choices; hash has its vertical is/is-not and four-type radio groups;
  the other predicates' radio buttons remain drop-downs
  (as are the like/dislike and star controls of "system:rating"), and an
  editor's rows don't wrap: a narrow window scrolls sideways. A filetype
  group partly ticked shows unticked (Qt's tree shows it part-ticked).
  Hash cleanup and acceptance warnings now use an owned Warning/OK notice;
  other predicates' warnings remain under the panels. Hash forced cleanup already
  asked "You sure?"; that question remains inline in the owner, with edits and
  acceptance blocked until answered. Native typed hash sets reconstruct lines in
  deterministic hash order; Qt can retain the order of an explicitly supplied
  tuple. Both preserve the selected algorithm, sign and query set. Generic active
  predicate Edit remains a separate scope; this hash slice exercises explicit
  values in the model and saved-default reopening through the native editor.
  The global Enter-on-radio preference remains outside this slice. Native warning
  styling uses the existing Slint notice rather than Qt's warning icon. Hash
  source regressions and PNG captures are authored; hosted execution/rendered
  inspection are pending.
  "Paste image!" takes the clipboard's bitmap if it holds one, else a file
  path, else the clipboard text as a path, as the reference does. A bitmap is
  written to a temporary PNG and hashed as a file of those pixels; its pixel
  and perceptual hashes, and every warning, are compared with the reference's
  for the same images (`oracle/record_similar_data_paste.py`, including a
  translucent bitmap). A local path on the system clipboard (as opposed to
  text) is read from the system's and is not replayed from the recording.
  The archived and modified date panels are checked, with the import and
  last-viewed ones, against the shared base class's recorded scenarios; the
  recorder ran import and last-viewed only, so the other two replay the same
  steps with their own time kind.
  A recent predicate is forgotten with a "forget" button where the
  reference has a trash icon. The star menu now saves/resets typed defaults
  immediately, surviving owner Cancel and keeping current fields unchanged on
  reset. Star Save can retain an invalid regex, as the reference's Save path
  bypasses its separate acceptance check; OK still reports the invalid regex.
  Its date/relative, views/viewtime, URL-type and cross-service rating
  comparability follows the actual reference. The like, numerical and inc/dec
  rating panels are built per rating service, with the service's name as a
  label and no selector, as the reference builds them (only the advanced panel
  has a service chooser). Per-service rating panels preserve
  the reference's omission of custom-default initialization; advanced rating uses
  it. Legacy defaults are imported into the same canonical typed store setting;
  unreadable future records stay lossless in imported options and inactive in
  editors. URL class defaults
  retain the existing native predicate's class-name identity. Date and fractional
  viewtime precision retain the limits above.

- **Still resampling under thread exhaustion** leaves the original image
  visible with Slint's nearest-pixel scaling when the OS cannot start its
  worker. It does not block the UI or poll for an unavailable result; a changed
  file, zoom or clipping plan can retry. Normal resampling remains unchanged.

- **Thumbnails on a scaled screen are resampled to its pixels** (area
  when shrinking, Lanczos when growing, as the reference resizes
  thumbnails), where the reference has Qt scale them as it draws. Slint's
  software renderer scales images by picking the nearest pixels, which
  made them blocky, so we never let it scale one. A selected thumbnail's
  border is at least 2 pixels wide (in the accent colour), so a selection
  shows with a thin or no border; the reference's is the border's width,
  with the cell in its selected colour.

- **A numerical rating's "3/5" over a thumbnail is measured in our font,
  roughly**: the reference sizes its box and places the stars after it by
  Qt's measure of the text in its font. We estimate the text's width
  (each character six tenths of the font's size), so a box with a "3/5"
  in it may be a pixel or two wider or narrower than the reference's;
  everything else in the ratings' layout is the reference's to the
  pixel.

- **The status bar has the page's and the network's parts only**: the
  reference's idle, busy-threads, CPU-busy and database parts aren't
  there (the daemon is never idle, and its threads and database aren't
  the client's). The network part counts what the daemon reads, which
  may run without the client; what it read before the client opened
  isn't counted, as the reference's session starts with it. The main
  window is titled "hydrus-rs", where the reference's is "main" with Qt's
  "hydrus client 688" after it.

- **The menu bar is drawn by hydrus-rs** (Slint's own can't be built from
  a list of entries), so it is the same on every system: macOS's isn't at
  the top of the screen, and menus stay inside the window. Hydrus's entries
  that hydrus-rs can't do yet are greyed out rather than left out, and a
  greyed tick box shows unticked whatever hydrus had. Left out: help >
  debug (hydrus's own debugging tools) and "about Qt"; the services menu's
  "administrate", for repository admins; the database menu's backup
  entries as hydrus has them for a database across several locations;
  and the
  undo menu's content undo and redo. Search predicate history now has native
  addition/removal consumers and confirmed clearing, checked against an
  executed actual Qt recording; its authored model/native replay awaits CI.
  Changes within one batch are kept in deterministic predicate order, whereas
  Qt emits a Python set difference whose internal order can vary between
  processes. Populated locked pages retain their badge and media after
  hidden-query Undo, including with synchronization enabled, as recorded
  from the reference.
  Hydrus's menu entries describe themselves in the status bar as the
  pointer passes; ours don't yet, and the history's latest page isn't in
  bold. Saving a session asks its name and its questions in one dialog,
  and says a name can't be had over the name box, where the reference
  shows a message box first.
- **The about window describes hydrus-rs**: its name, its own version
  beside the hydrus version it ports ("v0.1.0, porting hydrus v688, using
  network version 20"), and, on its description tab, the reference's
  lines that mean something for it (the platform and how it was built,
  ffmpeg and SQLite versions, the boot time, the directories, the locale,
  and the store's cache size, journal and synchronous modes and whether
  its temporary files are in memory, as SQLite reports them: the journal
  mode is written in capitals as the reference does ("WAL"), but the store
  runs synchronous FULL and keeps temporary tables in memory, so those lines
  say 2 and True where the reference says its configured 1 and False; the
  platform line ends "from a release build" or "from a debug build" where the
  reference's says "from source" or "frozen"); the Python,
  OpenCV, openssl, numpy, Pillow and Qt version lines and the transaction
  commit period (every write commits) aren't there, and the optional
  libraries tab lists hydrus-rs's own optional parts (ffmpeg, mpv,
  PDF, SVG, lz4, olefile, HEIF, AVIF and Jpeg-XL, which it has no decoder
  for) rather than Python modules. The boot time is in UTC, and there is
  no hydrus icon over the name.
- **A modal popup's dialog doesn't block the main window**, and "active"
  means the main window has the focus (a modal waits while another window of
  hydrus-rs is the focused one, and does not know of other dialogs, only
  its own). It pauses playing media as it opens (`pub( 'pause_all_media' )`)
  and hides the other windows made through `app_title::new` while it is up,
  showing them again when the job is released; windows made another way
  (nine are, among them the viewer's) stay. The variant that also hides the
  main window (the file migration dialogs, which hydrus-rs does not have in
  this form) isn't there. Waiting jobs are retried oldest first; the reference's
  set has no order. Only one real job is published modal so far, the
  database backup (the reference's `_Backup`); the reference's other
  `modal_message` jobs (the cache regenerations, orphan file records and
  so on) are not ported as modal where hydrus-rs has an equivalent, and the
  recorded hide-the-main-GUI case is not replayed by any test (it has no
  consumer). The
  `audit-options-popups-modal` tag is for the dialog's lifecycle, proved with
  the debug job and the backup.
- **The popup freeze's mouse-on-another-monitor condition**
  (`freeze_message_manager_when_mouse_on_other_monitor`) is not
  implemented (it needs a global cursor position: #94). Minimised and
  hidden freezing are (`audit-options-popups-freeze`).
- **The About description and optional libraries list hydrus-rs's own
  components**, by the owner's decision (2026-10-08), not Python, Qt or
  numpy: `audit-options-about-description` and
  `audit-options-about-libraries` are tagged on that footing. The tests show
  the reference's recorded tab rendered by hydrus-rs's formatter and
  hydrus-rs's own lines as a subset of the reference's labels.
- **The options window has only the options hydrus-rs honours** (so far
  those on twenty-five pages; the others, and pages with none, aren't there:
  on the connection page, the CA bundle and curl_cffi test; on the
  downloading page, the default download source, the
  number of subscriptions syncing at once and the failed-imports limit; on
  the maintenance page, idle time and shutdown, repository, sibling,
  deferred delete and idle work settings; on the duplicates page, the
  filter's colours; on the file
  viewing statistics page, the filters' own switches and the menus'
  stats; most of the gui page; on the importing page, dropped URLs and
  the work slots; and on the media playback page, the preview's zoom,
  re-centring, the checkerboard, animations, mpv, Qt's player and the
  system settings; the system page omits filesystem wake waiting, and the GUI
  has no periodic sleep checker of its own (the downloader daemon does); on the tag sort page,
  the namespace grouping list; on the ratings page, the example
  rating service's dropdown, the clickable examples, and the preview
  window's and dialogs' sizes; and on the thumbnails page, exact whole-bitmap fading
  and the rendering tech). Options' tooltips aren't shown;
  a box's title is a heading over its options rather than a frame around
  them; a sort's type is a dropdown of the types a page's sort control
  lists, where the reference's is a button opening a menu of them, and a
  collect's choices are checkboxes under its label, with its unmatched
  files' choice, where the reference's are a dropdown and a cog menu; and a time behind a button in the reference (the downloaders'
  waits after errors) shows its fields in place. Its search suggests only
  the options it has, their boxes, auxiliary labels and initial dropdown values;
  broader explanatory text on absent pages is unavailable. Application naming
  reaches every window's title (below, "Application display name on every
  window"). Regex favourites open in a child list editor rather than embedding
  that list on the options page; their changes still wait for the parent Apply.
  Exit confirmation honors the switch and auto-accept timeout (see Shutdown
  maintenance for the exit questions). Search position and
  remembering the last panel are editable. Connection/error-delay ranges follow the saved advanced mode
  when opening the window; changing that mode takes effect on reopening, as in
  the reference. Two options with the same label each go to their own
  row (the reference's both go to the last). The checker options editor
  has no help button, and raises a time below its least value to it when
  "apply" is pressed, where the reference's does as the focus leaves the
  time (the same, as pressing "apply" takes the focus).

- **The page chooser also offers saved sessions.** When there are saved
  sessions, a "sessions" button on the chooser's home screen (the second
  button, which the reference leaves empty) leads to them, as the pages >
  sessions > append menu does. The reference's chooser has no such button.
  Choosing one appends it to the notebook the chooser was opened for (the
  deepest one, from Ctrl+T), where the pages > sessions > append menu entry
  adds it to the top notebook, as the reference's menu does.
- **Appending a saved session shows no "loading session" popup.** The
  reference's append shows a popup, "loading session "work"…", while the
  session loads; the native append is done at once and shows none.
- **The page chooser takes the top row's digits too.** The reference takes
  only the number pad's; Slint doesn't tell them apart.
- **A closed URL downloader page's downloads wait** until it is reopened
  (Ctrl+U), and are deleted with it after the hour or when the client
  closes (or, after a crash, when it next opens). The reference's closed
  page imports on out of sight until it is destroyed; ours stops, as the
  close question's "This page is still importing." suggests, and a daemon
  left running without the client doesn't work on a page nobody can see.
  `crates/hydrus-cli/tests/serve.rs` and `crates/hydrus-gui/tests/gui/session.rs`
  check it.
- **A download's progress reaches its page within about three quarters
  of a second**: the daemon keeps what its queues are doing in the store
  four times a second, and the page looks twice a second. The reference's
  page reads its importer directly. The line itself is the reference's
  (`NetworkJobControl`, recorded for 337 jobs in
  `oracle/fixtures/import_status.json`), less its cog and error menus.
- **A URL downloader page shows every file its queue imported or found
  already in the database**, the reference's default presentation; a
  page's own presentation options (new files only, say) aren't applied
  yet, and the page has no sort or collect controls yet: its files are in
  the queue's order.
- **A gallery or watcher downloader page's list**: the page's
  "import options" button edits what new searches or watchers get (see
  the import options editor below), as do the "highlighted" boxes' own
  (and the highlighted search's file limit). Its
  downloader list is flat (the reference nests a site's downloaders and
  greys out ones that can't work). Its columns are as
  narrow as the reference's, which shows the status columns as single
  characters; their widths are fixed, but for the first, which takes
  the room left.
- **The "manage notes" dialog** now has the four live cog checks and
  both Notes Options controls. Current/all copying preserves Qt's JSON or
  naturally sorted human text, including an empty current note. Existing tabs
  retain selection; initial cursor preference affects newly created editors.
  The native multiline input exposes UTF-8 byte offsets while Qt uses UTF-16;
  regressions compare actual Unicode insertion outcomes and translated offsets.
  Viewer note middle-copy is implemented; its left-edit and right-hide gestures
  remain absent. Its notices ("Copied 2 encoded notes!") show beside the buttons rather
  than as a passing note over them, and the reference's shortcut to
  apply it isn't bound. Double-clicking beside the tabs doesn't add a
  note.
- **The "manage ratings" dialog**'s copy and paste are labelled buttons,
  its notices show beside them rather than as a passing note, and a
  paste's error is shown in the dialog's own panel; the error itself
  (after "the general error was:") is hydrus-rs's JSON parser's words
  rather than Python's, but for a bad service key's, which is Python's.
  A numerical rating pasted as a whole number (`1`) is copied back as a
  float (`1.0`), and an inc/dec count pasted as a fraction is ignored
  (the reference keeps it). Its controls are a fixed size, not the
  options' dialog rating size; its shortcut to apply isn't bound. An inc/dec
  control's middle click opens "edit value" with a spin box (0 to
  1,000,000) as the reference does.
- **The "manage times" dialog**'s date-time editor takes the date and
  time typed ("yyyy-MM-dd", "hh:mm:ss.zzz") rather than from a calendar
  and a time box, and the cascading step as milliseconds rather than
  hours, minutes, seconds and milliseconds. Its paste reads timestamps
  and the plain date forms ("2023-11-01", "2023-11-01 12:30:00",
  "2023-10-05T01:02:03.456") but not every date string the reference's
  date parser reads ("yesterday", "7/18/2023 8:32:00AM"). Its copy menu
  is a popup of the same entries; its notices show beside the buttons;
  its errors are in the dialog's own panel, and a JSON error's own words
  (after "the general error was:") are hydrus-rs's. The file modified
  time is changed on disk straight away, not in a cancellable job.
- **Forcing filetypes** renames the files straight away rather than in a
  cancellable job, and a file that can't be moved is copied but its old
  copy isn't queued for cleaning up as the reference queues it.
- **The "manage urls" dialog**'s copy and paste are labelled buttons
  rather than the reference's icons, and its questions are asked in the
  dialog's own panel. Its list sorts and selects as hydrus-rs's lists
  do (one column, "url").

- **Dragging across a list's rows with ctrl held** selects the range
  from the row pressed, as a plain drag does; the reference's adds the
  range to what was selected (or takes it away).


The search-undo entries (additions, removals, clear search history) act as the
reference's do but show no status-bar tooltips. The pages > history menu's
first entry is bold in the reference; the native menu does not bold it.

A page sorted by import time puts files with equal import times in a different
order from the reference (which keeps the order it was given them). The
thumbnail rearrange recording (`thumbnail_rearrange.json`) therefore sorts its
page by file size, which no two files of the fixture share.

### The selection tags box

The box's clicks, keys, middle-clicks, double-clicks and right-click menu
replay the reference's `ListBoxTagsMediaSidebar`
(`oracle/record_selection_tags_box.py`). Not ported: dragging over the tags
to select a run (the reference's `mouseMoveEvent`); scrolling a tag the
keys move to into view (`ensureVisible`); the keyboard going back to the
box when its menu closes (it stays with the window, so escape and the
arrows need a click on the box first); and the menu's "admin:" entries for
tag repository moderators (repositories are out of scope).

The media viewer's tags hover (`ListBoxTagsMediaHoverFrame`,
`oracle/record_viewer_tags_hover.py`) works as the box does, without drag
selection or scrolling a key-moved tag into view. As the reference's, it
stays up while its menu is open, and gives the keyboard back to the viewer
when it lowers.

## The media viewer (`hydrus-gui`)

- **Random and undo random are shortcut commands, as in the reference.**
  "media navigation: random" and "media navigation: undo random" (and first,
  last, and "remove file from current view") can be given keys in the media
  viewer's shortcut set, and have none by default, as in the reference; a
  shuffled slideshow's moves are random too. Undo random goes back to where
  the last random move came from. Unlike the reference's list of places, which
  holds indices that go stale when files are removed, ours keeps the place
  within the files left.

- **The top hover frame's drag button shows the file in your file
  browser instead.** The reference's lets you drag the file out to other
  programs (a chat, a web page); Slint can't start a drag out of its
  window, so the button in that place shows the file, selected, in
  Explorer, Finder or your desktop's file manager (its FileManager1 D-Bus
  service, as the reference's show-in-file-manager package uses, or else
  the folder opened), from where it can be dragged. The thumbnail's open
  menu offers "in file browser" only in advanced mode, as the reference's
  does (`oracle/record_open_menu_actions.py`). Dragging out for real is
  jkendall327/hydrus-mine#26.
- **The top hover frame's resize menu is drawn by hydrus-rs, and the
  window it resizes is not checked for the screen.** The move button's
  right-click menu (resize to fit, or to 50% to 200%) can be chosen with
  either button, as the reference's remembers, so it is hydrus-rs's own
  popup rather than a native menu, and sits right-aligned to the button.
  Moving the window to where the file was uses the window rescue rules
  (`window_rescue.rs`) over the monitors winit reports; the headless tests
  have no monitors, so the rescue of a window sized past the screen
  (the reference's "resize to fit" of a zoomed-in file) is untested. The
  move button's left press starts the platform's own window move
  (untestable headless; the tests see it asked for). The volume
  control's popup (the viewer's mute and the volume) shows while the
  pointer is over the button or the popup inside the hover; the
  reference's is a separate window under it.
- **Deleting from the duplicate filter differs in three small ways.**
  Going back over "delete both" undoes the deletion of both files, where
  the reference's `_RewindProcessing` releases the shown file twice (its
  loop names `media_result_a` for both) and so keeps the other skipped for
  the rest of the batch; ours is the evident intent. The delete lock's
  "inbox the duplicate filter's deletees" option is read as the batch
  commits, where the reference reads it as the file is deleted, so a change
  in between applies. And the filter counts as having done work (for the
  duplicates page's refresh on closing) once a deletion commits, where the
  reference counts it as the deletion is chosen.
- **The filters' view options and shortcuts menus change what the media
  viewer reads.** In the archive/delete and duplicate filters, the view
  options menu's window rows act on the filter's window (always on top,
  without its frame; "always on top (while playing)" does not follow the
  filter's playing), and its hover, background and rendering rows change
  the options as they do from the viewer, but the filters do not draw
  hover text in the background or honour the hover pop-in options. The
  shortcuts menu's "set current shortcuts" ticks a set for the filter
  window, whose keys are its own and take no custom sets. Opening a file
  externally from a filter's hover does not pause it, where the
  reference's does.
- **The animation buffer is sized at the file's own resolution.** The
  client's own player (ugoiras, animated WebP) keeps frames as the
  reference's `RasterContainerVideo` does, sized from "Memory for video
  buffer" with its formula (`oracle/record_video_buffer.py`), but it decodes
  frames at the file's size, not the zoomed size the reference renders at,
  so a file shown smaller than its size keeps fewer frames than the
  reference would; its frames are RGBA where they have alpha, where the
  formula counts three bytes a pixel, as the reference's does. The duration
  and frame count it sizes by are the decoded frames', not the file's
  metadata. Where the buffer holds a single frame, the reference's render
  thread counts a frame behind its decoder and shows each frame's
  neighbour; hydrus-rs decodes the same frames but keeps each as itself.
- **Viewer playback (`audit-media-viewer-playback`) is tested against the
  reference's decoded pixels, metadata, bar and volume rules, but not
  against a recorded mpv session of the reference.** Stills match the
  reference's own render pixel for pixel (`render.json`; the fixture's two
  WebPs are deleted after that recording, so they aren't shown); ugoiras and
  animated WebP replay `oracle/record_animation_playback.py`; a GIF, an APNG,
  webms, mp4 and flac play through libmpv with the reference's frames and
  times on the bar (`media.json`, the bar's arithmetic replayed against the
  reference's `AnimationBar` in `scanbar.rs`), and loop; and the volume and
  mute a playing player gets follow `preview_audio.json` (the reference's
  `GetCorrectCurrentVolume`/`GetCorrectCurrentMute`) as the viewer opens, as
  the options change and from its own control. For embedded cover art, the
  reference's mpv set up and loaded by the reference's own code
  (`oracle/record_mpv_cover_art.py`, with no video output: its embedded player
  needs a real display) picks the attached picture at its size, and the
  viewer's player picks the same; how the viewer then draws it (in place of
  the thumbnail, squared between bars) is not compared with the reference's
  pixels. Recorded but not replayed text for text: the
  seek-by-time steps made while *playing* (the recording freezes the clock,
  the viewer runs in real time, so the test checks only that a seek leaves it
  playing), the `GotoFrame` entries made while playing (they are the bar drag
  and the frame step, replayed paused and checked for pausing), and the
  status after a scan is released while playing (checked as: it plays on).
  The headless harness gives mpv a null audio output, which `headless::init`
  and `mpv::use_audio_output` set for tests only.

## The duplicate filter (`hydrus-gui`, `hydrus-duplicates::statements`)

Its comparison statements are checked by
`crates/hydrus-duplicates/tests/comparison_statements.rs` against the
reference's (`oracle/dump_comparison_statements.py`).

- **A batch is fetched in one read and committed in one transaction.** The
  reference searches the potential pairs in throttled fragments, re-reads
  the whole search space after every commit, and commits four decisions per
  round trip; that is most of why it is slow.
- **A mixed batch is the first pairs by the sort.** The reference fetches a
  random sample of the matching pairs (as many as the batch size) and sorts
  those; hydrus-rs takes the pairs that come first by the chosen sort, so a
  batch is the same whenever it is fetched. Pairs the sort cannot tell apart
  (equal file sizes) come in the order of their files' ids; the reference
  keeps whatever order its database gave them. The recording
  (`oracle/record_duplicate_filter_canvas.py`) is made with the reference's
  batch chosen this way, and replayed through the window
  (`tests/gui/duplicate_filter_canvas.rs`).
- **Going back undoes exactly what the decision did.** The reference, going
  back, forgets that the first file was to be merged or deleted twice (a
  typo for the second file), so a later pair with the second file can still
  be skipped as dealt with.
- **Group mode is recorded.** The group-mode scenarios of
  `oracle/fixtures/duplicate_filter_canvas.json` (the next group after a
  commit, and a group skipped whole answered no and yes) are replayed through
  the window. The reference picks the group at random (a random media id of a
  random potential pair); the recording pins that pick to the lowest media
  id. hydrus-rs's tests pin theirs to the group of the lowest pair by the
  kings' hash ids (`hydrus_store::duplicates::pin_random_group_choice`, a
  process-wide switch for tests that production code never sets). The two
  agree on the recorded database only by coincidence of how its ids were
  assigned, not by construction.
- **A batch's first pair is skipped if it can't be shown**, as every later
  pair is. The reference shows it.
- **"software/source metadata" is listed.** The reference makes the
  statement but looks it up by another name, so never shows it.

## Duplicates auto-resolution (`hydrus-duplicates`)

Checked by `crates/hydrus-duplicates/tests/reference_run.rs` on
`oracle/fixtures/auto_resolution_run.json` (the reference's suggested rules,
some fully automatic, run over generated pixel-perfect and near-duplicate
families, with an approval and a denial in between), and the reference's
database after that run migrated (`legacy_db/auto_resolution.tar.gz`).
Stored rules are checked by `oracle/fixtures/auto_resolution.json`, and the
in-memory predicate tests their comparators use by
`oracle/fixtures/media_tests.json`.

- **Pairs are tested in order of their kings' hashes.** The reference tests a
  rule's pairs in whatever order its table gives. The order matters when
  actions interact (a merge changes which pairs are left), so both sides
  are pinned to the same order when recording.
- **A pair's orientation is random, as in the reference**, when both ways
  round pass; tests pin it (no shuffle) on both sides.
- **A rule's queue is reconciled with the potential pairs before it works.**
  The reference moves pairs between statuses whenever potential pairs change
  anywhere. The queue a rule works from is the same either way; the counts
  shown between runs can lag until the rule next works.
- **Visual duplicates are computed bit for bit as the reference does**
  (`crates/hydrus-media/tests/visual_data.rs` on
  `oracle/fixtures/visual_data.json`): OpenCV's 8-bit blur, area resize and
  RGB to Lab conversion (with its own cube root) are reproduced exactly,
  and the edge map's float blur and resize in the operation order of
  OpenCV's AVX2/FMA build, so every histogram, edge map and verdict matches.
  On a CPU without AVX2 and FMA the reference's OpenCV takes other code
  paths and its floats can differ in the last bit; ours are the same on any
  CPU (only slower there).
- **The rule editor's preview** takes its sample in one search, the
  pairs with the biggest smaller file first, where the reference fetches
  random fragments of the domain's pairs (sorting each); "pairs searched"
  counts the domain's pairs within the rule's distance. A double-clicked
  list with no local pair says so under the tabs, not in a dialog.
- **The "review actions" window** lists a rule's pending pairs by their
  groups; the reference lists them in its table's order (when they were
  queued), which hydrus-rs doesn't keep. A double-clicked pair with no
  local file says so on the terminal, not in a dialog. The rule preview's
  lists take one row at a time as the reference's do (control and shift add
  none; recorded in `oracle/fixtures/preview_pair_lists.json`), and their
  right-click menu shows the selected row's two files in a new page in the
  same file domain. Pairs the sort cannot tell apart (the same smaller file)
  may come in another order than the reference's. Approving and denying work four pairs at a
  time off the UI thread, showing "approving: 4/12" on the button and, after
  four seconds, in a popup, as the reference does; the popup's text is
  checked between chunks rather than live.
- **Jpeg quality is read from the file's header** (its quantisation tables
  and sampling factors, as Pillow reads them), for "A has clearly better
  jpeg quality" and "is a progressive jpeg".
- **Time budget.** Without a GUI we are never idle: the active-time work and
  rest settings apply, and a rule with nothing to do is checked every
  minute rather than woken by new pairs.
- **URL class predicates match by the class's name** as it is now; the
  reference tests the copy of the class stored in the rule.

## Import folders and sidecars (`hydrus-download::folders`, `hydrus-parse::sidecar`)

Checked by `crates/hydrus-download/tests/import_folder.rs` on
`oracle/fixtures/import_folder_run.json` (a folder with `.txt` and `.json`
sidecars, filename tagging, a duplicate, an unsupported file, a file still
being written and a subfolder, whose new files are moved and duplicates
deleted), migrated from the reference's database before its run; by
`crates/hydrus-legacy/tests/sidecars.rs` on `oracle/fixtures/sidecars.json`
(400 random routers between sidecars, run on random sidecar files); and by
`crates/hydrus-legacy/tests/string_processing.rs` on
`oracle/fixtures/string_processing.json` (sorting and tag filtering steps).

- **Files are always imported from a copy**, as the reference does with its
  default "copy files to a temporary folder before importing" on; turning
  that off has no effect.
- **Filename tags aren't filtered by "storage" tag display filters.** The
  reference applies them, but its interface has no way to set one.
- **Import folders last saved before v7 of the format aren't converted**
  (they are reported). The reference saves a folder each time it checks it,
  so a folder in use is at the current version.
- **Progress is saved after every file**, rather than every ten minutes.
- **Nothing is published to a page.** The files a check imports are
  offered in a popup ("publish files to a popup button"), and its work and
  errors are shown in popups, as the reference's are; "publish files to a
  page" does nothing yet.
- **Changes from the command line are noticed within a minute** (the
  reference is told of changes by its dialogs).
- **Among tags whose human-sort keys are equal** (e.g. `straße` and
  `strasse`), a tag filter step's order is ours; the reference's is Python's
  set order, which differs from run to run.

Export folders (`hydrus-download::export`) are checked by
`crates/hydrus-download/tests/export_folder.rs` on
`oracle/fixtures/export_folder_run.json`: a regular export into subfolders
named by a phrase with `.txt` and nested `.json` sidecars, a synchronising
export of symlinks (clearing out what else was there), and an export that
deletes its files from the client, migrated from the reference's database.

- **Which filesystem a folder is on** decides whether filenames follow
  Windows rules. On Linux it is read from the mount table, as psutil
  does; on macOS it isn't known (so only Windows itself, or the "always"
  option, applies those rules), as when psutil can't tell.
- **Searches with "OR" as the search type** run as "AND" (every predicate
  must match); the reference's export folder dialog doesn't offer "OR".
- **What a run exported and removed is logged**, as well as shown in its
  popup while it works.

- **Where the filesystem ignores case, a moved sidecar keeps the
  lower-case spelling** (`a.png.txt`): both spellings seem to exist there,
  and we take them in the order sidecars are read. The reference, written
  for Linux, takes them in its set's order, so either may win.

## Simple downloaders (`hydrus-download::queue`)

- **A simple downloader page** uses an "edit formulae" button beside its
  chooser rather than a cog menu. The saved list supports editing, removal
  and adding defaults, plus reference PNG and clipboard-text import/export.
  Download controls sit under its boxes, not inside them.
- **Formula editors** support all six kinds, including recursive nested/zipper
  children and selectable inherited examples. Formula descriptions use compact
  typed summaries. The test panel accepts directly editable document text and
  key=value context lines, with automatic previews and background URL fetching.
  File fetch controls remain deferred. Native URL fetch controls use an inline URL
  field rather than the reference popup. Rule attributes use
  named fields and a list (activate a row to remove), rather than the
  reference's dictionary dialog.

Checked by `crates/hydrus-download/tests/simple_downloader.rs`,
`crates/hydrus-legacy/tests/simple_formulae.rs` (against
`oracle/fixtures/simple_downloader_formulae.json`),
`crates/hydrus-legacy/tests/gui_sessions.rs` (its pages in sessions) and
`crates/hydrus-gui/tests/gui/simple_downloader.rs`, and the formula editor
model/GUI tests against `oracle/fixtures/formula_editors.json`.

## Local imports (`hydrus-download::queue`)

Checked by `crates/hydrus-download/tests/local_import.rs`.

- **A local import (the reference's "import" page, `HDDImport`) is an
  import queue the daemon works**, as it does a URL downloader page's: its
  files are imported in order from their paths, each with its modified
  time as its source time, a missing one vetoed ("Source file does not
  exist!"), and, if the import says, each one in the database afterwards
  deleted (to the recycle bin, if the options say) with any sidecars its
  routers might have read. Its metadata routers (sidecars) run on each
  file once it is in the database, as an import folder's do (an error is
  shown as the reference's: 'Trying to run metadata routing on the file
  "..." threw an error!'); the tags to add to each file (from an "import"
  page carried over from hydrus) are added as a downloader's are.

Checked by `crates/hydrus-gui/tests/gui/local_import_dialog.rs` (against
`oracle/fixtures/local_import_dialog.json`) and
`crates/hydrus-gui/tests/gui/import_files.rs`; the routers and the
deleted sidecars by `crates/hydrus-download/tests/local_import.rs`.

- **The "review files to import" window parses its paths as the
  reference's does** (the same rows, order, filetypes, sizes, progress
  text and files to import, folders with and without their subfolders,
  sidecars and `Thumbs.db` set aside), but **it has no file or folder
  picker**: paths are typed or pasted into a box over its list, or dropped
  on it or the main window. Its "add tags/urls with the import >>" button
  opens the "filename tagging" dialog. Its "sidecars" tab edits the
  routers in the sidecar editors' window from a button (the reference
  lists them in the tab), and shows times in UTC (the reference, local
  time); a router's rows go through its processor in the order the
  sidecars give them (the reference's go through a set, so a slice or
  rows the human sort ties come out in no set order);
  the import-folder cached-path child now edits a complete private queue in
  memory and accepts it into the manager draft. Cancelling that child or the
  manager does not mutate the live cache; accepted edits survive cancelling
  only an existing folder's fields editor. Folder managers now acquire a
  crash-safe transient pause request before waiting for active workers to
  finish, then read the draft while holding an exclusive activity lease.
  Both requests and activity leases work across processes sharing the store.
  `oracle/record_folder_manager_lifecycle.py` records the real Qt manager's
  temporary pause, wait message and completion, and restoration of an already
  paused or unpaused state after Apply, Cancel and exceptions. Export management
  also notifies its scheduler in `finally`; import management notifies only on
  Apply. Native coordination uses owned file locks rather than Qt global
  running flags and temporary Boolean overwrites. It preserves live user pause
  changes, offers Cancel while waiting in the manager window, and releases
  requests on failed acquisition or save. Scheduler wakeups poll the inert
  request-file timestamp at one-second intervals instead of Qt publications.
  A crash releases the OS leases automatically; leftover unlocked files do
  not pause workers. Cancellation interrupts work between files, not inside
  an individual copy/import or database query, as in the recorded reference.
  Shared file-log menu parity (including all bulk-action questions and ignored
  retry regex filtering) remains independently incomplete.
  its simple tag lists use an owned shared autocomplete editor plus direct
  paste buttons, rather than Qt's inline autocomplete and tag list. The native
  child has Apply/Cancel within the filename draft, and holds the service/file
  selection fixed. Selected-file union edits preserve untouched per-file tags;
  explicit entry, autocomplete paste, direct paste and removal follow the
  recorded Qt distinctions. Unavailable clipboard text preserves the native
  draft and displays an error; Qt shows a critical message then raises an
  uncaught TypeError in this handler. The shared autocomplete's recent-tag
  history and complete tag-list keyboard/context operations remain separately
  incomplete. Advanced quick namespaces and regexes now
  use lists with the reference's accepted-rule actions and literal field values.
  The quick-namespace child and deletion question occupy the owning native
  window rather than separate Qt dialogs; namespace/regex header sorting is
  local to that editor, while Qt remembers its list-column state globally.
  Validation error details come from the native Python-compatible regex engine.
  Both inputs expose the shared component/help/favourites menus; native popup
  presentation omits Qt bold headings and action hover tooltips.
- **There is one review window at a time**: files dropped on the main
  window while it is open join its list, where the reference opens a
  second window.
- **Dropping files is not checked by eye**: the test drives the drop
  handler itself, since the X server the GUI is checked under has no
  drag source.

## Network requests (`hydrus-net`)

- **The `no_proxy` option is honoured.** The reference's own panel says it
  "DOES NOT WORK UNLESS YOU HAVE A CUSTOM BUILD OF REQUESTS": the option goes
  into the session's proxies dictionary, where `requests` does not read it (only
  the `NO_PROXY` environment variable), so with an http proxy set its requests
  to every host, a host named in the option and the local host included, go
  through the proxy (`oracle/record_network_job_options.py`). hydrus-rs keeps
  those hosts direct, as the label says. The owner decided (2026-10-14) that
  ours stands; the leaf is tagged on the test that replays the rest of the
  recording and asserts this difference.
- **Retry waits read as the reference's do.** A wait before a retry (a failed
  connection, a 503, a 429) shows "... - retrying now" or "... - retrying in
  4.7 seconds", renewed each second, and runs on into the second after its
  wake time, so a wait of nothing still takes a second, as in the reference.
- **Domain errors are counted as the reference counts them.** A connection that
  fails and is tried again counts once for each failure (and once more if it
  gives up), as does each wait on a server's 429; a status the job only records
  (a 500, a 451) counts for nothing. Errors are kept per host and port, and a
  scrub of a bare IP address clears nothing, as in the reference.
- **Pages are decoded with the web's own decoders.** A charset the server
  states is used as the reference uses it; otherwise, where the reference
  asks chardet, we take valid UTF-8 as UTF-8, then a `<meta>` charset, then
  chardetng's guess. The two guessers can disagree on short pages in legacy
  encodings.
- **A resumed download learns the file's size from `Content-Range`.** The
  reference takes the first response's `Content-Length`, which for a
  partial (206) response is only that piece's size, and so can stop early.
- **Requests may use HTTP/2** with servers that offer it, and ask for
  gzip, deflate, brotli and zstd compression. The reference's `requests`
  speaks HTTP/1.1 and asks for what it has installed.
- **Redirect targets are encoded by the URL parser** rather than by
  `requests`' `requote_uri`; both percent-encode what a URL can't contain.
- **Changed network options apply within a second.** The reference reads
  its options as it goes; the daemon reads the store's network and
  downloader options and bandwidth rules again each second, and uses them
  from then on (new requests use new timeouts, proxies and HTTPS checks,
  and the new job limits; a request already going keeps its slot).

- **A v697 database imports as its v688 source would.** `hydrus
  import-legacy` reads v697 databases as well as v688 ones
  (`oracle/make_v697_fixtures.py`; DECISIONS 2026-12-11). Dropped: a
  network session's last-touched time (v688 expires no idle session's
  cookies); a callable socket's page parser and a local process call's
  response-parsing settings and name (v688 has no use for a call's output);
  v697's options keys. v697 itself had already dropped cookies' secure flag
  and other attributes and expired cookies, so those come across as v697
  left them. A local process call v697 wrote is "hide terminal" and text
  mode, as v697's update makes it. External calls using v697's new hash
  parameters (md5, sha1, sha512) or its "single file metadata" pipeline
  are refused by the external-call decoder; registered calls are not
  migrated from either version anyway (below).

## Downloading (`hydrus-download`)

- **An unexpected failure's note is its message**, without the Python
  traceback the reference appends.
- **Oversized downloads are refused when imported**, not while downloading:
  the reference stops a download as soon as it passes the file filtering
  options' size limits.
- **Bandwidth rules and usage are the reference's**, checked against its
  own classes (`oracle/dump_bandwidth.py`), and migrated. Two differences:
  a subscription that has files to get but not quite the bandwidth to start
  is looked at again a minute later at the soonest (the reference's
  "waiting estimate" can be zero then, and its loop would retry at once),
  and the usage of the last minute before a crash is lost (it is saved
  every minute and on stopping).
- **Watchers are grouped by page name only.** A watchable URL sent by
  `/add_urls/add_url` starts a watcher on the named watcher "page" (by
  default "watcher") as the reference's does, but the open client does not
  show it as a page yet (a post or gallery URL's named page it does show:
  see GUI.md), and a check that errors pauses the watcher without the
  reference's five-second status display.
- **A pause switched from the command line takes up to half a minute** to
  reach a running `hydrus serve` (it looks again that often while paused);
  the reference's menu switches act at once.
- **Nothing is published to a page.** A subscription's popup while it
  works, its messages, and the new files it publishes to a popup button
  are shown as the reference shows them (and the messages logged). In its
  popup, the download it is doing has no stop button of its own (the
  popup's cancel stops the subscription where the reference's would; its
  stop button is off where the reference's is on while it runs, and it has
  no cog or error menu there).
- **Subscription changes made from the command line reach a running
  `hydrus serve` within five minutes.**
- **Full subscription exchange transport** supports modern reference container 90
  JSON and PNG without dropping query history or cached header metadata. Legacy
  subscription type3 versions1–10 now import through the actual list. The original transport menus are wired; clipboard text and JSON/PNG import menus now
  add to the staged list directly, as the reference's list control does (all
  three import choices; only export opens a window). A bitmap on the
  clipboard is read before its text, and PNG or JSON files dropped on the
  list are asked about first, as the reference's list does
  (`exchange_bitmap_drop.json`); the clipboard's bitmap is read through
  `arboard`, which on Linux sees an image only when the owning program offers
  one in a format it knows, and cannot tell "no image" from "could not read
  it" (the reference's separate "Problem loading from clipboard" is only
  reached when the PNG encoding fails). The reference's words for a dropped file that is not there are hydrus's own ("Cannot file-mirror ... the source does not exist!"); here the downloader window and the list say the operating system's. The downloader window shows a review of what a paste or drop brought and asks on "import", where the reference asks its final question at once. Not checked against the reference: its "Pasted N items!" notification, its "select objects from list" choice on a paste or drop, and the "problem importing!" dialog title (here a line of the window). Winit's own delivery of a dropped file to these windows is not tested (only the files it would hand over). Historical file-cache
  versions 1–7 now upgrade within the exchange codec, with recorded order,
  timestamp, note, count and example preservation. A repeated seed in a
  historical cache is dropped, first one winning, as the reference does when it
  first indexes the cache (recorded with a list export). Version-1 notes of any
  scalar type (text, integer, float, boolean, None) become text as Python's
  `str()` makes them; a list or dictionary note fails explicitly. The exchange
  codec applies generic URL encoding without a client's URL-class configuration;
  custom class-specific rewrites remain outside this recorded slice. The
  read-only database importer (an old install's subscriptions, import folders
  and sessions) reads caches of versions 1–7 too, with the same upgrades
  (`record_legacy_seed_caches.py`); there a URL seed's comparison form is
  worked out from the client's URL classes, as for any seed saved before version 8.
  Missing histories now ask the original message, title and decisions before
  staging; accepted missing logs are marked missing until the next open (see below). The list owner now stages modern imports and
  persists both histories. JSON file export/overwrite and multi-file JSON/PNG
  import are wired. Known unrelated types now warn after permitted objects are
  added, including within nested lists. File selections keep their accepted
  prefix on unreadable/invalid files; future-version failures warn once and
  continue later files. Missing-history rejection continues the remaining
  package, and the last accepted row remains selected. Native exception bodies
  differ from Qt, and registered unrelated objects are classified without fully
  validating each type's internal payload. Each file/package has the existing
  16 MiB/4096-object limit. Unsupported subscription payloads still fail loading
  their entire package rather than partially decoding its histories. Staged and saved reset/retry exports now refresh the
  original file-count/example caches and forget hashes of retried files. Fresh
  native query exports initialise counts and the example file seed and are
  marked unsynced with default velocity, exactly as the reference's add-query
  header is; the reference's own Sync then recalculates velocity, next check
  and the example gallery seed on load (recorded in
  `subscription_header_resync.json`), so native does not compute them.
  An import accepted with missing query logs is stored as the reference stores
  it: the query has no log of its own and the next open of manage subscriptions
  asks "Missing Query Logs!" (continue / back out) before writing empty logs
  and resetting the headers; until then the subscription pauses itself with the
  reference's message when it is next due. The pause does not mark the cached
  header "missing" (log status 2) as the reference does, because native keeps
  the mark in its own list of missing queries. The reference also asks about
  surplus "orphaned" logs on that open; native keeps unreferenced history only
  in a package it is exporting, so there is nothing to ask about.
  Editing checker options leaves a cached header whose history the dialog does
  not hold unsynced with the words "will recalculate when next fully loaded",
  and recalculates the velocity, words and example gallery seed of one it
  holds (an imported one, or one read for an export, reset, retry or
  duplicate), as `Subscription.SetCheckerOptions` does
  (`subscription_checker_edit.json`). The reference only recalculates a loaded
  history's check times; native also reckons the next check of an unloaded
  one at once instead of at its next load, and the example gallery seed is the
  first of the last ten where the reference picks one at random. The
  reference applies a checker edit when the edit panel's `GetValue` builds the
  subscription; native applies it to the draft as soon as the checker options
  window is confirmed, and (as the reference) only when the options changed.
  The "Missing Query Logs!" question text is taken from the source of
  `ClientGUI._ManageSubscriptions`, a nested function a recorder cannot call,
  not recorded. The window tests replay the slow-thread preset; the dead and
  alive checker edits are replayed against the exchange crate only.
- **The manage subscriptions dialog is a first pass.** It lists the
  subscriptions and can delete, pause/resume, scrub delays, check
  queries now and select by query text, add and edit subscriptions,
  merge, separate, lowercase, retry, reset, and overwrite downloader and
  checker options, and deduplicate. Import options can be copied as the
  reference JSON container, pasted and cleared within the dialog's draft.
  Subscription export/import opens a staged modern-container child (remaining
  exchange modes are noted above). Multi-group merge now stages only primary/name
  decisions until every group is answered, matching the actual Qt cancellation
  boundary (`oracle/fixtures/subscription_merge.json`). All absorbed owners go
  before casefolded name allocation; surviving original names remain reserved,
  including a primary's old spelling on a case-only rename. Like Qt, compatibility
  uses downloader names even when their stored keys differ, settings come from
  the primary, and overlapping query texts keep their separate histories. The
  existing native bulk transaction moves queue identities before deleting
  absorbed subscriptions; no histories are rebuilt or deduplicated by merge.
  It doesn't reckon bandwidth waits (the
  error/delay column is empty unless the subscription is delayed). It
  doesn't pause subscriptions while open, as the reference does: "apply"
  writes only what the dialog changed, so a subscription the daemon ran
  meanwhile keeps what the run found, unless the dialog changed the same
  query. Add and overwrite downloader use a separate gallery list; Slint
  has no native modal-parent API, so the subscriptions window disables its
  controls while that list is open. Like the editor's existing chooser,
  it currently flattens hidden and non-functional galleries into one list.
- **The edit subscription dialog** has no multi-site downloader warning, and
  no "additional tags" or file log compaction number in the query editor.
  Its downloader choice is one list (the reference puts the downloaders
  not on show, and those that don't work, under further entries); its
  retry buttons are two buttons where the reference has a menu. Editing a
  query's text to differ only in case is allowed (the reference refuses
  it, as a clash with itself), and renaming a subscription to differ only
  in case doesn't add " (1)" (the reference counts its old name as
  taken). Its queries' bandwidth waits ("recent delays") aren't reckoned.
- **The sidecar editors** edit a router's destination in a window of its
  own (the reference embeds it in the router editor), list "Which
  type?"'s descriptions in its message. JSON object names now use the actual
  ordered add/edit/delete/reorder workflow with staged owned text children;
  the native list/text-child geometry differs from Qt. JSON sidecar formulae
  use the reusable HTML/JSON editor;
  router testing uses per-source tables instead of a notebook. Router queues
  import/export clipboard text and PNGs through the shared staged review window,
  rather than Qt's separate chooser dialogs. Router import now preserves the
  compatible subset of recognised mixed objects and shows the reference's type
  and direction warnings; ordered multiple-PNG imports stop at the first failed
  file and retain earlier successful packages for review. The subset is appended
  only after accepting that review, so cancelling review discards it; Qt appends
  each successful package immediately to its still-unsaved queue. Count notices
  are represented by the staged review rather than separate per-file Qt notices.
  Source/destination editor samples, filename conversions, JSON formula data and
  timestamp stubs round-trip. Non-stub timestamps and unsupported processors are
  rejected before staging rather than silently dropping information.
  Typed router/subsidiary exports now use the reusable title/description/width PNG
  child and retain the reference type/count/size summary in its header. Selected
  queues export as one bundle, as the actual non-named router control does. The
  separate export-each-object-to-PNGs dialog remains absent for named subsidiary
  parsers; Qt does not offer it for metadata routers.
  Export-folder search results
  are not yet supplied as media examples (manual exports are).
- **The string processor editor** receives starting strings from the sidecar
  owner's first example, including source processors before their own processing.
  A package mixing steps with other objects gives its steps, with the
  reference's warning about the rest
  (`oracle/record_processing_exchange_mixed.py`). A string processor is
  appended as one nested step, as the reference does (#185): the list shows
  its summary ("some conversion", for the one holding a converter), running it leaves no strings (`ProcessStrings`
  has no case for it), it exports as it came, and it has no editor (the
  reference's `_Edit` has none for it either).
  "add" lists its kinds' descriptions in
  its question. A sorter's or match's error for a regex that won't
  compile is in hydrus-rs's words, not Python's ("That regex did not
  work! ..."). Match and sorter regex favourites use a description chooser
  that copies the phrase to the clipboard, plus a shared manager. The .* control
  presents component menus in a compact popup palette rather than nested
  submenus. Help links remain absent. Favourite phrase and description are edited
  together in a row form, where the reference uses sequential dialogs.
  A converter step added or edited from the processor takes the processor's
  example text as its own example when applied (the window is given it);
  the reference's keeps the converter's own example.
- **The string converter editor** persists the last accepted conversion
  in its owning store and reads preserved reference options until a native edit.
  Store-less embedded API callers retain the previous in-memory fallback. Conversion regex fields have component/replacement group
  controls; their help and favourites menus remain absent. Its date phrase link
  is shown as text. Date conversions execute and update live previews. Advanced parsing
  uses Jiff's diagnostic reasons rather than Python's; English directives and
  common ISO/English automatic dates are supported. By the owner's decision,
  the easy parser ("datestring to timestamp (easy)") matches a hydrus install
  **without the `dateparser` library**, where `ClientTime.ParseDate` is
  `dateutil.parser.parse`, plus the English relative expressions `dateparser`
  reads. Non-English text, fuzzy text, Unix timestamps and words such as
  "noon" are not parsed (use the advanced strptime step). It reads: ISO 8601,
  RFC 2822 and HTTP dates, numeric dates (month first, day first when only
  that is valid; two-digit years within fifty years of now), month names,
  ordinals and weekdays (moving the date forward to the weekday), 12- and
  24-hour times, `UTC`, `GMT` and `Z` (other zone names such as `EST` are
  ignored, and `UTC+9` reads as POSIX does, west of UTC), filling a missing
  part from the clock as dateutil does; and relative expressions (`now`,
  `yesterday`, `2d ago`, `a day ago`, `two hours ago`, `1 year, 2 months ago`,
  `in 3 weeks`, `last week`, `yesterday at 5pm`) with dateparser's month and
  year arithmetic. A corpus of 247 forms recorded from the reference
  (`oracle/record_dateparser_corpus.py`: relative forms with dateparser,
  the rest with it disabled) all match, dateutil's odd readings of digit-only strings
  included (`010203`, `-1`, `120`, `1 2 3`). The other callers of the
  conversion follow a dateparser-less install too: a `Retry-After` date is read
  by it (between a minute and a day), and `Last-Modified` is read only in the
  fixed `Thu, 20 May 2010 07:00:23 GMT` form (taken as local time, as the
  reference does). The Client API/search `system:time` predicates already use
  the reference's dateparser-less grammar; the date editor's pasted text reads
  only plain forms and does not fall back to the easy parser as the reference
  does. Locale-dependent
  date phrases use English/C forms. Advanced parsing validates Python's
  six-digit microsecond limit, ignores recognised UTC/GMT/system timezone names
  as Python does, and rejects year zero and non-Python directives. Jiff's
  compatible local-time resolution chooses the earlier repeated time and shifts
  nonexistent times forward; platform-specific Python choices can differ at DST
  transitions. Platform-specific strftime extensions such as %s are outside the
  supported format grammar. A bad hex or base64 string's error is in
  hydrus-rs's words too where Python's says more.
- **The import and export folders dialogs**: an import folder's filename
  tagging is added for a tag service chosen from a list beside "add" (the
  reference asks which in a dialog, which can be cancelled; there is no such
  step here), the example path for the tagging dialog is the first importable
  file among the folder's first 25 entries in the file system's order, as the
  reference's is, so which file that is (recorded: `zz.png` among 26 texts)
  is not replayed, and edited in the "filename tagging"
  dialog's boxes (see "review files to import"). An export folder's
  query is typed as the Client API's tags rather than through the search
  autocomplete. Its example refresh now queries actual stored media and supplies
  up to 25 results to the sidecar test panel. Unlimited example queries use stable
  file-id order (the reference returns a Python set); limited local queries use
  the recorded size ordering. All-known-file limited queries use the native
  search's deterministic size ordering rather than the reference's random sample
  when that domain cannot sort at database level. They
  don't pause the folders while open, as the reference does.
- **Options > maintenance and processing**'s repository processing,
  sibling/parent sync and deferred table delete timings are kept and
  edited, but nothing reads them yet: hydrus-rs has no repository
  processing, and it syncs siblings/parents and drops tables as it writes
  rather than in background work. Their boxes lack the reference's one-line
  explanations, aren't collapsible, and aren't imported from a legacy
  client's options.
- **Tags > autocomplete for one or two characters**: the search dropdown
  lists only exact matches for text of up to the "do-not-autocomplete
  threshold" (two characters), so `d` and `do` list nothing for a tag
  `dog`. The reference's dropdown listed `dog` for both in
  `record_flow_tag_relationships.py`, though its own exact-match database
  search for them returns nothing and its threshold says the same; the
  recorder could not find why (a stale list is the likeliest). Texts longer
  than the threshold match as the reference's do.
- **Tags > sync**: hydrus-rs applies siblings and parents as it writes, so
  "sync now" always finds nothing to do, and its idle/normal switches are
  kept without a background-work consumer. The review reports each service's
  current sync state but has no pending-work scheduler to control. The
  siblings and parents windows' status line says which services apply the
  pairs and that "Changes stay here until Apply; tag displays update
  immediately after Apply", not the reference's "are fully synced" and
  background-sync sentences (`flows::tag_relationships`).
- **Database > db maintenance**'s deferred delete switches are kept without
  a consumer: hydrus-rs drops tables as it writes.
- **The duplicates page's preparation tab**'s "regenerate search tree"
  and "regenerate search numbers" ask the reference's questions but then
  only refresh: hydrus-rs builds its search index afresh and counts
  searched files directly, so there is no cache to regenerate. The resync
  reports in one finished popup, not a cancellable progress one. Working hard tells `hydrus serve` to search whatever
  its idle and normal time switches say (it has no idle time of its own).
  The tab's name always hides the percentage once over 99% done (the
  reference's option for it isn't kept). The auto-resolution tab can't
  review rules' actions yet, and a rule's status can't say
  which rule `hydrus serve` is working on ("searching", "resolving"): it
  says "working".
- **The auto-resolution rule editor** takes its searches as terms typed
  a line each (as the Client API reads them), where the reference has
  search autocompletes and a live count of pairs; its location button
  opens the "multiple/deleted locations" list straight away (the
  reference's offers a menu of single domains first). The
  comparators nested in an OR or AND comparator have no export/import/duplicate
  buttons (the rule's own comparator list does), and its custom
  merge options are edited in their own window (the reference embeds
  the editor). A relative comparator's time delta and range are
  in milliseconds, where the reference has a time widget. The rules and
  comparator lists import one png or json at a time (the reference's picker
  takes several), and a file that can't be read says "Problem importing!"
  with the reason as the reference does, though not its separate text for a
  payload that decodes but can't be understood (whose `{path}` the reference
  never fills in). A hydrus-rs rules png given to the comparator list is a read error there, where the reference would warn which object types it refused.
- **The "test A or B using search terms" comparator's search** is the
  reference's metadata conditional search
  (`oracle/record_metadata_conditional_editor.py`), less a bug in its
  `ResultsFetch`, which falls through in two ways: with no OR being built,
  typed system predicate text lists nothing (its system results are
  overwritten by a tag search, which finds nothing for it); while one is
  being built, typed tags list nothing (the tag search is skipped). hydrus-rs
  lists typed system text that can be tested on one file (filesize and limit
  can't, and stay unlisted, as in the reference) and searches tags whether or
  not an OR is being built (DECISIONS.md, "where the reference has a bug,
  ours stands"); the test asserts its own listing on those recorded steps.
  Predicates that can't be tested on one file (limit, filesize), pasted or
  kept, stay in its list but are dropped from the comparator it gives back,
  without a word, as the reference's `MetadataConditional.SetFileSearchContext`
  drops them; a conditional read back from a saved rule keeps what it held,
  as the reference's deserialisation does.
  Its results have no favourites tab, as the reference's. The OR button's
  editor lists as a metadata conditional does, but its tabs selector still
  offers favourites and children.
- **The file log window**'s "additional urls" don't show the URL a URL class
  would actually fetch or refer from; "open files' locations" for path
  sources opens each file's folder rather than selecting the file in the file
  manager (the reference's `ClientPaths.OpenFileLocations`, recorded in
  `oracle/record_file_log_selected.py`); and the file log menu
  of a downloader page's list (not the window) leaves "search for URLs"
  greyed out.
- **The import options editor** keeps a typed-line field for the tag filtering
  whitelist, with a detached shared write-tag autocomplete editor for it and
  for each service's additional tags (the reference embeds its tag inputs in
  a dialog, and this one lacks the tag list's multiple-selection and
  maintenance right-click menus). Each tag service's cog menu is a set of check boxes in the
  box rather than a menu. Note names remain
  typed lines, and note renames use "parser name -> saved name" rather than the
  reference's two-column list.
  The tags page's "set a filter for already-exist test" isn't there.
  A saved byte limit too big for the reference's spin box (over 1,048,576
  of its unit) is shown clamped there and written back clamped when the editor
  is accepted; here it is kept until it is edited. The editor's clipboard error
  is the reference's text, but ends with the parse error's own text where the
  reference's has the Python exception (`JSONDecodeError(...)`); the subscription
  list's paste error is still a shorter message of its own. The prefetch and tag
  pages' settings are compared with the reference's panels, and the editor's
  output is run through a URL queue (prefetch: which pages the site is asked
  for, the seed's status and note) and a local-import queue (tags of a new, an
  inbox and an archived file) against recordings of the reference's engine
  (`import_options_consumers.rs`). Not driven: prefetch by sha1 or sha512 (md5 is driven)
  hashes, and in gallery, watcher and subscription importers (same code).
  The shared location button's flags for local-only, combined-local-only and
  no-multiple choices exist in the model and are replayed against the
  reference's button, but no window uses them yet.
  The destination and presentation location buttons are drop-downs of the
  reference's menu, its "multiple/deleted locations" row opening the list
  window, with a label beside them saying what is chosen (the reference has
  one button whose popup menu has check marks). The list of kinds' summary of a
  presentation location that is neither all my files nor all local files says
  "in another location" where the reference names the domains.
  It always lists kinds as the
  reference's "simple mode" does (hydrus-rs has no option for it yet).
- **The merge options editor** asks its select dialogs as a row of
  buttons (no service or action preselected), and edits the note merge
  settings in a box of its own rather than a dialog.
- **The tag filter editor** imports/exports reference JSON with an additional
  inline clipboard/file panel before naming an import. It does not yet offer
  repository serverside tag filters in the load menu (remote repositories are
  not functional). Favourite names/save/delete persist
  immediately as in the reference; filter changes reach the owner on Apply.
  An exported filter is the reference's Tag Filter object in Python's JSON
  format, but its rules are listed sorted by tag slice where the reference
  lists the editor's blacklist and then its whitelist (or, for a saved
  favourite, the order it was made in): a client reads them the same
  (`oracle/record_tag_filter_favourite_exchange.py`). Text that is not a Tag
  Filter gets the reference's messages (text it cannot read, a list of another
  kind of object for the three kinds `HydrusSerialisable` itself defines); for
  other kinds of object and for the reason a malformed object is rejected the
  text after "the general error was" is ours, not Python's exception.
- **"clear and load" a session**: when pages object to closing, the
  question has "yes" and "no" (the reference's also has "no, but show me
  the pages", and its "yes" is only enabled after a moment).
- **The search log window** can't yet export URLs to a png, import new
  URLs, or export the selected page objects (greyed out).
- **A subscription query's logs**, opened from the query editor, change
  the query at once; the reference edits a copy that the dialogs'
  "apply" keeps or "cancel" drops. A query added in the dialog has no
  logs to open until it is applied. Likewise an import folder's file log.
- **Subscription concurrency** now uses the persisted 1–100 maximum,
  with the reference's default of one, single-flight subscription IDs,
  live changes, global pause admission checks and a 120-second finished-run
  buffer. Native Options and subscription drafts do not pause the daemon
  merely because an editor is open; the reference subscription manager has
  a separate pause-for-editing state. Concurrent script/import changes still
  use the existing optimistic merge boundaries rather than a global editor lock.
- **Import options that run a program on each imported file run it, but
  the calls they name are not migrated.** The registered external calls
  (Options > external programs) are not carried over from the reference's
  database, so migrated entries name calls this client does not have until you
  set them up again and choose them again; the first import to need one
  pauses the importers, as the reference does for a call it does not have. The
  migration warns where they are set (which defaults, subscriptions, import
  folders or downloader pages).
- **There is no browser impersonation** (the reference's optional
  `curl_cffi` connections); requests are always plain ones.

## Downloader definition editors

- The parser test panels take their example parsing context from three boxes
  (url, post index, other variables) where the reference has one dictionary
  button. Like the reference's, a content or page parser's test parse leaves
  out the post index (a subsidiary parser's sets it to 0); the url, other
  variables and relative-url joining are replayed from
  `oracle/fixtures/parser_context.json`. After a fetch the page parser's url box
  keeps what was typed, as the reference's does, and the context holds the
  encoded url (its fetch texts, requests and cookies are replayed from
  `oracle/fixtures/parser_fetch_http.json`).
- The test panels' results read as the reference's do ("*** N RESULTS BEGIN ***",
  one sorted line per result worded by its kind, posts separated by the
  reference's break, a veto as its own line; `oracle/fixtures/parser_preview.json`).
  Times, hash decoding, tags that clean to nothing, nested and merged posts,
  the subsidiary editor's panel, errors and an empty document are replayed
  from `oracle/fixtures/parser_preview_format.json` (in a zone that is not
  UTC). Not matched: after a parse error's message the reference prints a
  Python traceback, which hydrus-rs leaves out; a JSON formula's error for text
  that is not JSON gives the decoder's reason in its own words (Python's
  `JSONDecodeError('Expecting value: line 1 column 1 (char 0)')`); and a time
  in the last day or so of year 9999 (past what the date library holds) reads
  "unparseable time" where the reference may still show it. The reference's
  "unparsable tag, will likely be discarded" cannot happen for parsed text,
  which is always a string. The panels, downloads and string converters share
  one reading of Python's `int()`, `bytes.fromhex` and Python 3.13's
  `base64.b64decode`.
- URL classes and single/nested gallery URL generators have native lists and
  rule editors. Their duplicate button creates new keys and unique names.
  Domain lists and regex lists use one rule per line. A nested generator's
  members are a list with `add` (a chooser) and `delete` buttons as the
  reference's; its chooser is a window of tick boxes over the editor rather
  than a dialog, and the warning "No remaining gugs available!" shows in the
  editor beside an ok button. Page/content parsers and direct URL-class links
  have native editors and reference JSON/PNG import/export. Login editors
  remain follow-up work.
- Timestamp content editing now uses the original single source-time choice,
  including normalisation of unset/obsolete saved types and real date-converted
  metadata reaching file seeds.
- Invalid example details use the native URL rules' error wording. The
  reference retains stale referral/next-page examples after a match failure;
  the native editor clears all derived output. A changed list asks before
  cancelling; cancelling an individual child editor discards its draft.
  Association notices appear inline, and dependent-generator deletion
  confirmations are combined into one question before deleting the selection.
- Gallery paging rejects invalid index/delta input on Apply. Delta is 1 to
  65536, as the reference's spin box allows. The native editor exposes zero
  based path indices or a query parameter name directly.

## URL classes

- **A URL missing a required query parameter is reported by that
  parameter's name.** The reference's message names whichever parameter
  its loop looked at last (which varies from run to run).

## Downloader parsing (`hydrus-parse`)

Checked by `crates/hydrus-legacy/tests/formulas.rs` on
`oracle/fixtures/formulas.json` (random formulas on random documents) and
`crates/hydrus-legacy/tests/page_parsers.rs` on
`oracle/fixtures/page_parsers.json` (random page parsers, with subsidiary
parsers and every kind of content parser, on random documents).

- **`<template>` contents are parsed by the current standard.** HTML is
  parsed by the current HTML standard's algorithm (html5ever), as browsers
  do. The reference's html5lib predates parts of the `<template>` rules: it
  drops table cells and rows inside a template and moves a template out of a
  table, so formulas walking such markup find different tags there. Real
  pages rarely put table parts in templates or templates in tables.
- **A JSON "deminify" rule whose references form a cycle is a parse error.**
  The reference recurses until Python gives up and the parse crashes.
- **A parsed time that doesn't fit in 64 bits is ignored.** Python's
  integers are unbounded, so the reference keeps a "time" like 10^21 seconds
  and fails later, when the database can't store it. We treat it like any
  other unreadable time.

## Serving files (`/get_files/file`, `/get_files/thumbnail`, `/get_files/render`)

Byte ranges are checked by the `file_ranges` conformance scenario, renders by
`crates/hydrus-api/tests/render.rs` on `oracle/fixtures/render.json`.

- **Byte ranges the reference fails on are answered.** A range ending at
  exactly the file's size is clamped to the file (the reference promises a
  byte more than it sends, and the response never completes); a range
  starting past the end with no end gets the whole file (the reference's
  response never completes); a suffix longer than the file gets the whole
  file (the reference fails with a 500).
- **`Content-Range` of a suffix range (`bytes=-100`) names the range's real
  end**; the reference writes the suffix length there.
- **Rendered WebP is lossless.** The reference encodes lossily at the quality
  asked for (80 by default) unless it is over 100; only a lossless encoder is
  available to us, so every WebP render is what the reference gives for a
  quality over 100. PNG and JPEG renders decode to exactly the reference's
  pixels. The same goes for ugoiras rendered as animated WebP; as APNG
  (their default), their frames and timings are exactly the reference's
  (`oracle/fixtures/ugoira_render.json`).
- **A ugoira frame without a duration takes the default (125ms)** when its
  timings (in a note) are fewer than its frames; the reference fails with
  a 500.

## Popups (`/manage_popups/*`)

Checked by the `popups` conformance scenario.

Popup width Options controls are staged, imported and persisted, and reach the
real oldest-ten popup consumer. Both clients capture a card's width policy at
construction; Apply affects newly displayed cards while existing cards retain
their limit. Qt uses padded averageCharWidth with a sample-text fallback; native
Slint measures the bold-font sample because it has no averageCharWidth API.
Approximate pixel widths, wrapped-text size hints and the summary-bar minimum
therefore differ with the platform font/layout. Both support variable width up
to the cap, forced fixed width, and the gauge's 90% minimum. This two-control
slice does not add freeze-on-other-monitor, freeze-when-minimised or Client API
cookie/header notification switches. Popup/notifications parents remain Partial.
Actual Qt staging, bounds, loaded raw values, serialization/reopen and existing/
successor card geometry and real pending-eleventh queue admission are recorded
by `oracle/record_popup_width.py`. Authored
native/store/model regression source awaits hosted CI; no Rust runs locally.

- **The popups are the store's**, so the daemon's Client API and the
  client share them: the client shows the oldest ten ("in view", as
  `only_in_view` lists them), whether or not it is open, and a dismissed
  popup leaves the list at once (the reference's GUI clears dismissed
  popups on its next refresh, within a second or so).
- **The daemon's own popups are, so far, subscriptions', import folders'
  and export folders'**: their work as it goes, messages, errors and new
  files. The reference also shows other jobs at work as popups (downloads
  from the menu, maintenance, database jobs); hydrus-rs doesn't yet.
- **Popups outlive the daemon, unless their work does**: those for work
  going on are forgotten when the daemon stops or starts (as the work has
  stopped), but messages and finished work stay until dismissed. The
  reference's popups all go when it closes.
- **Live popup actions stay in their producer process.** Clipboard payloads
  persist with the job, while callables and questions use owner-qualified SQLite
  requests. The native clipboard, callable and yes/no controls consume these
  current values. A yes/no click immediately finishes/dismisses the row and
  commits its reply; the retained producer reads it afterward. Callables execute
  serially outside producer locks on its weak polling task (up to 250ms later),
  with current callbacks and ownership checked before each effect. Question and
  action changes publish synchronously. Rebinding or accepted main-window close
  retires unconsumed GUI calls, while committed answers survive. A producer drop
  or daemon restart removes executable handlers; finished clipboard messages
  remain copyable. This does not add reference-only maintenance/menu producers,
  modal job windows, popup freeze rules or download/cancel parent completeness.
- **A popup's `network_job`** says its URL, status, speed, bytes read and to
  read, whether it is done and whether it failed, as the reference's does;
  the popup/API shape does not yet carry the network review's typed wait
  reasons. Its connection/domain/server-bandwidth/engine flags still read
  `false`, `true`, `false` and `false`, and `total_data_used` is what this
  request has read.
- **An error's "traceback" is its text**, and its title is "Exception", as
  the reference titles the errors it raises itself: hydrus-rs has no
  Python traceback to show.

## Repositories (`/manage_services/*`)

- **Commit pending only gates the pending routes.** The Client API permission
  editor's "commit pending" permission is checked against the recorded
  permission rows, and the pending-counts and commit routes check it (the test
  reads the counts with a key that has it and is refused for one that lacks it);
  nothing can commit to a repository (`commit_pending` passes the
  permission check, then answers 422).

- **Pending content can't be committed.** hydrus-rs doesn't talk to
  repository servers (the PTR, file repositories), so `commit_pending`
  checks the request as the reference does and then refuses it (422).
  Pending counts and forgetting pending content work as in the reference
  (the `manage_services` scenario, on the `repositories` fixture).

## Locking the database (`/manage_database/lock_on`)

- **The database stays open while locked.** The reference closes its
  database connections; we stop every read and write, move the write-ahead
  log into the database file and leave the connections idle. A copy taken
  while locked is complete either way, but on Windows the files can't be
  moved or deleted until the lock is released.

## Client API input checking (`hydrus-api`)

- **Booleans are not numbers.** `/edit_ratings/set_rating` rejects `true` or
  `false` for a numerical or inc/dec rating service (Python counts a bool as
  an int, so the reference stores `true` as one star).

- **Service review** currently uses a service dropdown in place of the reference's nested local/remote/type tabs. It shows native counts, id/key controls and refresh; the id button says "The service id is: N" (the reference's words and ids, recorded) in the window, not in an information dialog. The long service descriptions and repository/IPFS account administration remain unavailable. Local trash clear/undelete, double-confirmed deleted-file-record clearing and all three local rating-clear populations are implemented; bulk rating choices and confirmations use native inline controls rather than Qt popup menus/dialogs. Opening a replacement review retires the previous owner's pending maintenance confirmation.

- **Local service management** uses an add-kind dropdown and inline confirmation text rather than Qt popup menus/modal questions. Rating colours use validated #RRGGBB text fields (the reference's colour pickers cannot hold an invalid colour; the recorded colours are applied as given) with four live, independently interactive rating examples; named SVG stars are chosen from the list of installed and user SVGs and drawn in the editor's examples, on thumbnails, in the viewer and in the preview window, and as the default star where the SVG is not there (as the reference does); Qt and resvg rasterise differently, so the outline is a ring of copies of the SVG rather than the reference's stamped feather, and the tests compare what is painted (70% or more overlap with Qt's) rather than its pixels. The viewer's and preview window's hover popups draw the same shared graphic but have no test of their own. The reference hides the choice when it finds no SVGs; here the installed ones are built in, so it is always offered. Remote repository/IPFS/account edits remain unavailable here. Client API listener settings are available, including HTTPS, the normie welcome page and the external URL overrides (see the Client API entry below). A concurrent registry change rejects Apply and asks the user to reopen the editor; expensive full count rebuilds run inside the atomic service transaction. Successful Apply refreshes displayed selection/viewer tags after source-service deletion, including a locked page whose files stay fixed.

## Manual file exports

Manual export uses the scheduled export folders' filename and sidecar code.
The preview paths, selected-name collision suffixes, removal question and
trash/export-and-close confirmations match `oracle/fixtures/export_files.json`,
as do filenames and copied bytes from the real reference export worker.
Windows also accepts a forward slash at the final folder/filename split, using
the reference's Windows filename sanitization for the preceding directories.
After a failed export, confirmed trashing now moves the fully exported prefix
to trash, matching the reference. Cancellation before deletion suppresses all
trashing, even after the last copy; deletion commits in batches of 64. Sidecars
run before copying. Native cleanup errors retain the original export error and
the count of earlier committed trash batches, rather than leaving an unhandled
worker exception. Exact-source Linux validation and independent rendered review
passed at `da6fb4d35` (2,201 tests, including 715 GUI and 67 media tests).
Evidence (checkpoint `da6fb4d35`, in git history before 2026-10-08). Qt pauses its worker on
critical-error acknowledgement before cleanup and can observe cancellation during
that pause. Native displays errors inline and can immediately begin already-confirmed
cleanup; the recorder intercepts the dialog and does not prove timing parity.
Native source/path preflight precedes sidecars and is stricter than Qt. Paths
are checked by components and canonical subfolders, and existing symlinks,
exports into managed file storage and overwriting a source pathname are
rejected. Copies replace destinations atomically through a sibling temporary file;
existing hardlinks are detached so other directory entries retain their bytes.
Existing sidecars are detached before routing for the same reason.

The window offers the reference's interactive pattern-shortcut clipboard menu;
the selected-files tags sidebar supplies actual display counts, local sorting,
copy/search/relationship/favourite menus and owner cancellation. Its generic
maintenance → regenerate tag display action, advanced experimental display-type
switch and full keyboard navigation remain unported. Native shortcut menus do
not reproduce Qt's bold heading or action hover tooltips.
Successful "Export and close" closes the review window. Native failure or
cancellation retains it for review; Qt closes its review frame after worker
completion (not the whole client). Cancellation completes
an in-flight copy before stopping between files. Progress is in the review
window rather than a separate popup job. Removing rows refreshes filenames
immediately; the reference retains cached paths until the phrase or directory
changes.

The imported export phrase, filename limits and default export directory are
reused. The exporting option supplies the starting manual directory; changing
one manual window does not change that option. Native settings keep resolved
paths rather than Qt's portable text, with imported relative paths resolved
against the source database and native relative input against its database.
The blank preference uses the home `hydrus_export` folder, including Windows
USERPROFILE when HOME is absent. Legacy manual trash preference and default
sidecar routes are not yet mapped; choices for these made in the window persist.

## Tag relationship editors

The siblings/parents editors share write-autocomplete, counts, decorated
suggestions, manual fetch and add-only paste with Manage Tags. The reference's
tag context menus and favourite/children tabs are not connected yet.
Import/export are direct clipboard and .txt buttons rather than two popup
menus; both import add-only, as the reference's only menu entries do. Relationship
rows are loaded synchronously when the dialog opens, so opening a service with
very many pairs can pause the UI; reference background fetch/progress states
remain to be ported. The port commits and recalculates display immediately,
so it shows that behavior instead of the reference's background-sync status.
Repository reasons, their recent/fixed suggestions and rescinds are
supported, but account/moderator permission warnings and the moderator reason
bypass are not implemented. Pending changes are persisted; uploading still depends on the
repository uploader's existing capabilities. Self-pairs are staged after the reference's
"Loop problem!" message, and a batch that makes a loop within itself, or gives
one sibling two ideals, is staged as it is, as the reference stages them (its
repairs look only at the pairs already there; the display graph ignores the
pairs that would loop or give a second ideal, as the reference's does). Both
"Loop problem!" messages show with that title over their text. A pair that leads into a loop
already there (staged or stored) raises the reference's second "Loop problem!" message,
listing the path ("one->two->one"); native chases the paths one list order, where the
reference's follows a Python set's, so several loops may list in another order. Manual background sibling/parent synchronization
remains separate future work.

## Detailed embedded file metadata (`hydrus-gui`, `hydrus-media`)

The sections and raw EXIF clipboard values are checked against
`oracle/dump_embedded_metadata.py`; the real panel's PNG note, visibility,
read-only text, sorting and basics tree are recorded by
`oracle/record_embedded_metadata_window.py`, including PDF document fields and
non-local behavior.

- HEIF, AVIF and JPEG XL embedded metadata is currently empty because the
  existing image decoder does not open those formats as Pillow's plugins do.
- Non-UTF-8 IPTC bytes are decoded lossily, rather than by the reference's
  `NonFailingUnicodeDecode` charset guesses.
- Malformed XMP that the XML parser rejects is empty where BeautifulSoup may
  recover a partial tree.
- A missing or unreadable local file shows its read error within the window;
  the reference logs an exception while opening the window with basics alone.


Tag display configuration uses immediate atomic graph/count publication instead
of the reference's background sibling/parent sync. The native application table
uses a zero source id solely to represent an explicitly empty queue; absent queues
retain the default of applying the service's own rules. Deleting the last source
from an explicit queue preserves its empty intent. Native settings preserve
unknown JSON fields and unedited service settings. The application
window uses ordered native lists and an inline source selector, and a service dropdown where the reference has a tab per tag service. Display/search
uses a numeric zero for the reference's nullable "always autocomplete" threshold.
Manual/background sibling/parent sync remains unimplemented.
Autocomplete configuration refresh preserves any open manage-tags draft; its
location editor always exposes the permitted file domains.
Display/search edits merge unedited services and setting areas from the current
database. Concurrent edits to the same area use the last successful Apply.


The native parser editor model supports all nine content kinds and typed test
context. Native page/content/parser-list and direct URL-class-link windows are available.
Recursive subsidiary creation/editing, deletion, separation and source-time sorting
are available. Subsidiary queues import/export complete standalone wrappers via
clipboard text and reference PNG, preserving separators, sorting, recursive
pages and inert editor data. Selected queues duplicate without replacing parser
keys; deleting selected rows asks the recorded confirmation. Invalid/mixed-type
packages are rejected atomically instead of partially importing valid rows.
Test-data
URL fetches use a window-local downloader engine: progress appears in the test panel
rather than the daemon job review. Closing an editor or the formula test panel
leaves its request to finish and drops the result, as the reference does; while a
fetch runs, hydrus-rs disables the editor's fetch controls, so a second fetch
cannot be started over the first (the reference lets both run and shows whichever
finishes last). The page editor's fetch control has the
reference's texts and gauge but no cog menu, and an invalid url's message is shown
in the editor rather than in an error dialog. Its requests use the same headers, cookies,
network settings and accounting machinery, and their usage is merged safely with
the daemon. All six native formula kinds and subsidiary parsers
can be imported/exported; their editor-only reference data is preserved.

The URL-class links panel uses a parser chooser and explicit staged link/clear
actions. Downloader package import automatically links parser example URLs;
the reference API/redirect review tab remains deferred. API/redirect source
classes are excluded because their targets own
the parser. The temporary-variable content kind is also editable here, while
the reference page editor normally limits its creation to lookup scripts.

Changed parser links are rejected if another editor removed their URL class or
changed it to a kind that cannot own a parser. Reopening the links panel then
shows the current eligible classes; unrelated class edits are preserved.

Client API key edits made through native persistence now take effect on the
next authenticated request through a durable permission revision, including
existing sessions. Changed/revoked keys lose their previous restricted search
results; a stale in-flight search cannot restore them. The database unlock
endpoint authenticates its cached admin key while the native store is paused.
The detached GUI model saves a whole key edit only on Apply and rejects stale
concurrent editor state; Qt service review applies list actions immediately.
Opening the API's base URL follows the reference (the configured port and https; "The service is not running..." with no port) until a running daemon reports its own listening address, which then wins so that command-line `--port`/`--bind` overrides are honoured (the reference has no such overrides).
A key edited onto another entry's key is refused with the reference's "key collision" words, shown in the open editor (the reference shows a modal once its editor has closed).
The access-key window opens separately from service review; the reference
embeds its list within that panel. "add from api request" opens the
reference's waiting window and takes the first request the running daemon
records (the daemon, not the GUI, serves the API, so the request travels
through the store, polled twice a second; registration is a ten-second lease
that timer renews, so a crash closes it within seconds instead of leaving it
open; the renewal rides the UI timer, so a UI thread blocked for over ten seconds lets it lapse); `hydrus api-keys listen` remains
for a store without a GUI. Key-change
questions use an inline edit panel and generated-key button. Listener changes
may take up to one second; current requests drain for at most ten seconds
before restart. HTTP logs omit query strings and credentials.
HTTPS: the generated certificate is made with rcgen and aws-lc-rs rather than
`cryptography`, so its serial number and key bytes differ but every field the
recording checks (subject, SAN, ten-year validity, RSA 2048, SHA-256, a
traditional-form unencrypted key, read-only files) matches. The reference
listens on IPv4 and IPv6 separately; hydrus-rs binds one address (IPv4
loopback, or all IPv4 interfaces for non-local). Plain HTTP sent to the HTTPS
port gets no answer, as in the reference. A pair is read when the listener
starts, so replacing the files takes effect on the next listener restart (any
settings change, or a restart of the daemon), not mid-run. The two lines the
reference's "half a pair" error shows as two popups are one message in the
Client API status.
The three external overrides are shown in advanced mode only. In the
reference's current source those rows are hidden unconditionally
(`if False:`); showing them follows the owner's request (2026-10-08) to have
all three controls. As in the reference, nothing reads them: no link
hydrus-rs copies uses the overrides, and "view in a web browser" always opens
`127.0.0.1`. The port override is text, as in the reference; a number stored
by an older import is shown as its digits.
The normie page is the reference's HTML verbatim (service name, software
version 688, API version, and the local/any-host line filled in as the
reference fills them).
Listener reconfiguration retains the same API state, so session keys continue
to use the current permissions after rebind; revocation still invalidates them.

The base-URL button prefers the daemon's actual listener over the service's
configured port to support native CLI overrides. It falls back to the saved
configuration when the daemon does not report a listening address.

Clipboard URL monitoring runs while the desktop is open. Fatal clipboard access
errors use the shared popup queue so they remain visible on downloader and
notebook pages. The reference watcher policy and toggle resets are replayed from
`oracle/fixtures/clipboard_urls.json`.

Login script types, bounded JSON/PNG interchange and credential/temporary-variable
validation are available through native script, step and credential editors.
Script/domain edits wait for parent Apply; advisory questions appear inline.
Request arguments, cookie matchers and VARIABLE/VETO response parsers are editable
and used by actual HTTP script tests and confirmed domain attempts. Domain add/script-choice and session-status/reset controls remain absent. Domain credentials reproduce validity/delay/activation behavior;
the domain list omits logged-in cookie expiry and displays future delays as raw
timestamps. Imported credential maps do not retain arbitrary dictionary iteration
order; entry checks follow the recorded normal-before-hidden control order.
Full preserved credentials are loaded without discarding fields; independent
script/domain Apply preserves concurrent edits to the other half of preferences.

## Network session and HTTP-header management

The session browser's "create new" offers the reference's two types (web domain,
hydrus service). The service choice lists the repositories by name; a hydrus
service session is keyed by the service key's hex, as the existing ones are. With
no repository "hydrus service" is refused ("Choose a hydrus service for this
context."), where Qt makes the "hydrus service default" context. Both name the
service wherever the browser lists a context ("hydrus service: <name>"). A domain
is lower-cased and refused if it is not one; Qt keeps what was typed ("Example.com")
and, for something that is not a domain such as "not a domain!!", makes a session
with an empty domain. The dialog's opening state, title, notes, defaults, offered
services and the sessions made are replayed from
`oracle/fixtures/session_create.json` (`oracle/record_session_create.py`).

The header editor trims its key and value and refuses a newline in either with
the reference's words (`oracle/record_headers_fields.py`), and opens on the
reference's example (`Authorization` for `hostname.com`). It also demands an
HTTP header name (the reference takes any text: `X Token`, `X-Ünicode` and an
empty key, which it refuses with its newline words, are refused here with
"Enter a valid HTTP header name."). The list opens in the reference's order
(context, key, value, state, reason) but a header added or edited in a
session stays where it is until the window is reopened, where the reference
sorts again at once.

The cookie editor's "set expires from now" holds its delta to the reference's
control's range (a delta below 1200 seconds is raised to it; above 200
years of 366 days the control keeps the extra seconds of the day it was given
but stops the days, so +100000 seconds becomes +13600, as recorded) and begins at what is left of
a coming expiry, else 30 days (`oracle/record_cookie_expiry.py`). It shows
the expiry as UTC seconds with a "session cookie" box that opens ticked where
the reference's cookie had no expiry, not the reference's
"expires in 2 hours" text; typing a UTC second or ticking the box has no
counterpart in the reference, whose only way to set an expiry is the delta, and refuses an empty name with its own words where
the reference uses its newline ones.

Cookie and HTTP-header editing uses detached native drafts with Apply/Cancel;
Qt cookie-list actions take effect immediately, while its header list is staged.
Changing a cookie's name/domain/path replaces the old identity, while Qt adds the
new identity and leaves the old cookie. Native editing preserves secure and
other attributes and exposes the secure flag; the reference's cookie editor
recreates a cookie without exposing these attributes. Native validation also
rejects invalid HTTP field names, cookie delimiters, relative paths and impossible
UTC expiry values; empty cookie/header values are accepted as valid HTTP data.
Expired cookies remain visible until manually removed, while Qt periodically
clears expired cookies when opening a session. Header duplicates use valid `-2`, `-3` suffixes instead of
Qt's human-name suffixes containing spaces. Automatic header approval uses a
separate desktop question window rather than a JobStatus popup. It watches fresh
daemon snapshots and displays one question per pending header blocking live jobs.
A Later/close action leaves approval pending and suppresses the exact header/job
set until either changes. A changed header must be reviewed anew; Qt's validation
process does not guard its answer against concurrent value edits. Requests resume
on the engine's next approval check (currently up to five seconds).

The browser can inspect imported service sessions and create domain and
service sessions; drag/drop cookie imports remain deferred.
Clipboard export uses the same five-field format as Qt, so secure and other
attributes are omitted and clipboard imports reset them; Netscape imports preserve
secure/HttpOnly instead. Cookie-list imports use the existing Apply/Cancel draft.
Native imports validate every cookie before changing any draft or store and reject
an entire malformed multi-file selection; Qt can leave earlier accepted files or
cookies in place when a later item fails. Imports are bounded to 8 MiB per input
and 10,000 cookie identities per file/clipboard; UTF-8 is required for files.
Netscape expired cookies remain visible but are never sent. Confirmation text uses
plain domain lines for large lists rather than Qt's compact summary layout. Empty sessions are
explicitly persisted in the native store. Refresh preserves a cookie/header
draft; reopen reloads committed changes. Browser create and confirmed clear
actions take effect immediately. Passwords and cookie values remain ordinary
local database fields, as in the reference.

## Bandwidth and current network jobs

The reference's jobs panel has no cancel or override and its bandwidth panel takes no typed domain; these are native-only. A typed domain cannot name a port, so the tests reach a loopback server through a proxy, and the settings reload the engine does after a rule is saved is called directly rather than through the application's settings poll. The reference's package import writes each object as it goes; hydrus-rs's save is conflict-safe (native-only), and the rest of the import is compared with `oracle/fixtures/package_import.json`. One recorded difference: the reference leaves a re-imported nested generator's members pointing at keys that no generator has (the key it regenerated for the member after copying the nested one), while hydrus-rs points them at the member's new key. Forced filetypes: the reference's forcing action calls `ChangeFileExt` with the file's already refreshed filetype, so it moves nothing and the file keeps its old extension (recorded in `force_filetype.json`, `disk`); hydrus-rs renames the file, as `ChangeFileExt` itself does when given the old filetype. Where the reference copies (the move failed, or the path is in use) hydrus-rs copies when the media is shared with another install; a rename failing at the file system (cross-device) cannot be reproduced on one mount, so that is only tested with an injected failure in the store. The copy's cleanup job is queued, but the reference's one-hour delay is not compared.

Native bandwidth review uses numeric bytes/requests and seconds with a monthly
switch in one detached rules window, rather than the reference's nested amount
and time widgets. Rule usage and monthly charts are inline in the all-context
window, rather than Qt's separate per-context window. Monthly bars display each
month's exact byte label with proportional height instead of QtCharts axes.
Usage-age filters use request counts like Qt, exclude ephemeral usage contexts,
and offer custom seconds plus show-all and optional specific rules. The native
last-age preference is stored separately from imported Python options. History
deletion is transactional; per-context reset generations prevent old engine
flushes/snapshots from restoring deleted usage. An active daemon resets those
trackers and wakes bandwidth waiters at its next heartbeat. New explicit contexts
can be added by domain; existing subscription and service contexts remain editable
through their usage rows.

The selected context's detail shows the reference's "Current usage: N/s" and
"All time usage" lines, whether it "uses default rules" or "has its own
rules", and one line per rule worded as the reference's gauge rows ("used 1/10
requests in the past 1 day", `oracle/record_network_data.py`) as text, not
gauges. Its "[data|requests] in the past [seconds]" line takes the span in
seconds rather than the reference's days, hours, minutes and seconds buttons, and
the usage-age choice has "this month" besides the reference's span and "all time".

The engine keeps a typed wait for each job, and the jobs list shows it at the
position the reference's engine would hold the job (validation, bandwidth,
login, free work slot, running), replayed for real jobs against
`oracle/fixtures/network_job_waits.json`. The order of the engine's gates
differs: hydrus-rs checks a just-woken computer and domain errors before
bandwidth and login, the reference only once a job is ready for a slot, so a
job held by both is listed where hydrus-rs first holds it. A job waiting for a
custom header's approval waits for the Client API to approve it (its status
says so) where the reference asks in a popup ("waiting in user validation
queue"). Selected-job context and obeys-bandwidth details are also inline, and
cancel/override controls are explicit buttons. Login-script waits remain outside the implemented engine.
Local snapshots are published by the daemon without requiring its Client API;
expiry disables stale controls and saved bandwidth history remains available.
The jobs window's refresh control is the reference's: "manual refresh" to begin
with, or a snapshot every so many seconds (never under 0.05; the reference's
interval is minutes, seconds and milliseconds boxes, native's one number of
seconds). The speed column is titled "current speed" as the reference's is. A
job's right-click menu is the reference's (recorded in
`oracle/fixtures/network_jobs_panel.json`), with these differences: a hydrus-service context
is named by its key, where the reference looks its service's name up; and the
contexts are also listed in the detail under the list, which the reference lacks.

"Reset default bandwidth rules" resets the global and default contexts the
reference names (not the downloader default, which it leaves) and keeps every
specific context (`oracle/fixtures/bandwidth_reset.json`).

## Tag migration

Migration opens from Tags > migrate, service review or Manage Tags. The global
entry uses the configured or remembered default tag-dialog service, without a
selected-file restriction; an unavailable service uses the migration editor's
existing fallback. The Tag Editing options page exposes both default-service
preferences.

Service-to-service tag migration uses a stable WAL reader snapshot and bounded
atomic destination batches rather than the reference's temporary source tables.
This prevents source-equals-destination deletions from skipping rows and fixes the
source membership for the entire job. A long job retains a SQLite read snapshot,
so concurrent writes can grow the WAL until migration completes or is cancelled.
One migration runs per open Store; a second job is rejected promptly so a normal
reader remains available to the UI. The reservation is released on error or cancel.
Display graph/count publication happens after each relationship batch, following
the existing native immediate-sync design; large graph rebuilds occupy the writer
but run outside the UI thread. Pause/resume waits after the current atomic batch,
as the reference does; cancelling also wakes a paused job. Closing the settings
window leaves its independently retained progress job alive. Native progress is
a separate window rather than an embedded message-manager popup; it follows the
reference phase/speed text, paused override, immediate cancel/dismiss controls
and delayed completion dismissal. The native timer checks the strict integer
three-second deadline every 80 ms; the reference manager/checker polls it.
Hydrus Tag Archive/tag-pair archive sources are read-only snapshots, including
hash-type inference, rather than opening the reference's writable archive job.
Native archive output uses the actual Python SQLite schemas and commits atomic
bounded batches; the reference commits its long archive transaction during job
cleanup. Cancellation retains the committed prefix. Existing hash/pair metadata
is revalidated and preserved. The reference's existing MD5 archive picker can
leave its SHA256 dropdown selected while disabled; native pins the actual archive
kind, avoiding relabeling its existing hashes. Source and destination must be
different archive paths. Native output does not run the reference's optional
post-job VACUUM/ANALYZE optimization.

SHA256/MD5/SHA1/SHA512 conversion uses known stored digests; unknown conversions
are skipped, while same-kind all-known archive copies retain unknown hashes.
Selected-file/domain filtering converts through SHA256. Pair gates use actual
current and pending storage mappings and the sibling terminal ideal, rather than
implied display counts. Count gates reload a fresh reader snapshot after each
source batch, matching the reference's current service counts and ideal chains
while source pagination remains stable. Repository migration retains
pending/petitioned content locally; uploading is outside this window's scope.
The reference's fixed Mass Migration Job reason is offered as an editable petition
reason in the native window. The speed label counts accepted source entries,
including destination entries already in the requested state, as the reference does.

Go freezes the entire migration request. Applying an already-open filter or location
child after the confirmation appears changes only the next job's settings.

## Downloader definition interchange

Downloader interchange uses text clipboard contents and selected PNG/text files;
the downloader import window also takes a bitmap on the clipboard and files
dropped on it (`exchange_bitmap_drop.json`; the other exchange windows do not,
as the reference's other panels have no drop target of their own). A clipboard
holding local file paths is not read as the reference's `IngestClipboard` reads it. Exported PNGs carry
the real reference pixel/payload format with a small plain header. A malformed
or unsupported item rejects the whole package, with an actionable error, rather
than the reference importer's partial skips. The window also has a "back" that
returns from the review to the input, which the reference lacks (it declines at
the final question). Payloads/pixels are capped at
16 MiB, bundles at 4096 objects, and recursive formats at bounded depth. Old
container versions and recent URL/parser/formula versions are upgraded;
earlier unsupported versions must first be re-exported by the reference client.
Unknown processing steps/conversions are rejected before staging because their
native execution forms cannot retain all original data. Native/runtime fields
take precedence over preserved auxiliary editor fields when exporting edits.
Mixed downloader package import accepts URL classes, GUGs, page parsers, login scripts and domain metadata;
standalone formulas/content nodes belong in their matching native editors.
Exports and imports go as the reference's panels do: the export list starts
empty and is filled by its add buttons' choosers ("select gugs" and the rest,
with their dependencies), rows are deleted from it, and "save PNG" first asks
with the end-user's summary; an import, once the package is reviewed (a
native step: the reference starts at once), shows the "select objects to add"
chooser when "select objects from list" is on (by default in advanced mode),
each new domain metadata package's detail in a notice of its own (the first
eight), the final question, and the "Successfully added" notice, then closes
(`downloader_package.rs`, `domain_metadata.rs`, replaying
`mixed_login_packages.json` and `domain_metadata_packages.json`). The
questions and choosers are drawn over the window rather than as dialogs of
their own. Mixed login script
duplicates ignore key/name; new imports keep script names, regenerate keys,
retarget existing matching example-domain links and preserve current domain
credentials/activation/delays without configuring new example domains. Standalone
login-list imports retain their separate nonduplicate-name policy. A nested
generator imported again is new again (its members' keys were regenerated the
first time), as the recording's repeated import shows. A package's other
objects (formulas, content parsers, anything not a downloader object) are
skipped, and one with nothing else says "I found N misc objects in that png, but
nothing downloader related." (as an error, not a warning dialog); an import
leaves the first downloader by name as the default when there is none
(`downloader_import_selection.json`). Like the reference's bandwidth manager, an import stops adding
rules at the first package (in domain order) that has none, so a headers-only
package keeps later packages' rules out until they are imported again
(recorded in `domain_metadata_packages.json`).

Tab context menus expose close, select, move-page, sort-pages and send-down submenus,
rename, duplicate, collapse, grouped close and per-notebook saved-session
append/save actions. The remaining page-selector child workflows are deferred. As in
the reference, a page not opened/initialised contributes zero to the size sort;
kept file counts and persisted importer progress still participate in count sorts.

Tab refresh and advanced page-weight information now follow the reference popup.
Recursive refresh skips unopened descendants and preserves notebook selection;
importer refresh re-sorts media without starting paused transfers. Duplicate
sidebar counts are read when the active page is rendered rather than dispatching
an independent background sidebar job.

The tab popup's new-page actions now target their notebook and preserve an
explicit insertion anchor through the chooser. The four default insertion
positions import and apply through GUI Pages. A removed destination or insertion
anchor is rejected before creating importer queues. Unlike the reference's
retained `_next_new_page_index` after a cancelled chooser, native cancellation
clears that pending position so it cannot affect a subsequent page creation.

Named GUI session saves now retain selectable immutable snapshots; automatic
`last session` synchronization writes the live session; a separate historical
autosave timer now observes the configured period and idle-only preference and
suppresses unchanged saves. Idle input tracking covers every native application
window and the shared Client API activity marker; system-wide mouse movement
outside these windows remains unobserved. Historical
backups from imported legacy databases are not migrated; the current imported
session is retained as the first backup when overwritten. Backup loads start fresh transfer/live-job state while retaining saved queue
settings and file/gallery logs. Early native snapshots without importer-state
data cannot restore queue-backed pages; snapshots recorded by this implementation
include that data.

Bulk tab closing asks as the reference does when a closing page has an
importer holding items or at work (`src/reasons_dialog.rs`): the message with
each objecting page's reason, "yes" (disabled for 1.2 seconds), "no" and "no,
but show me the pages", which opens a "Go To Page" list with a button for
each objecting page. The dialog is a plain window of buttons (`ChoiceButtonsWindow`),
not Qt's dialog: it does not block the main window, and its buttons are in a
column, not a row. Other context submenus remain deferred.

- Hash clipboard actions honour the booru prefix option, but do not show the
  reference’s missing-digest warning or its transient hashes-copied notification.

Duplicate and collapse tab actions now work on native page trees; collapse uses
the native default local search domain (my files). The broader reference default
local-location preference is still deferred. An accepted collapse freezes the media shown when its confirmation
opened; if its source keys have left their shared notebook, it does nothing.

A formula editor's "import" of a png that is an image but carries no formula
is refused with hydrus-rs's error under the reference's "Problem loading!"
title.

## Downloader and URL display

The native display editor uses a tab selector and an inline yes/no/cancel question
instead of Qt's notebook and modal question dialog. Native gallery selectors use
an explicit "show other downloaders" switch for the secondary choices. URL display
preferences are a separate durable native setting; the legacy domain manager's
URL-class visibility keys are not imported. Until edited, all installed URL classes
and unmatched URLs are displayed. No site-specific display defaults are installed.
An open media viewer refreshes its links within one second after Apply. Invalid
unmatched URL text retains the reference's "unknown" label but cannot launch the
system browser. URL links are right-aligned in the ratings hover frame; long labels
are elided and the native media viewer does not add the reference's hyperlink
context menu to these links (the existing URLs menu remains available).
The tag-dialog default service and remembering preference are consumed by native
manage-tags windows. Their service tabs are limited to local tag services; the
reference also offers repository tag services. Missing or unsupported saved
services fall back to the first local service by name.
- The file-search options page exposes the default tag service, initial search
  synchronization and `system:everything` visibility; its remaining
  autocomplete and search-limit controls are absent. Tag-editing exposes only
  service memory and the default service; ManageTags currently has local tag
  service tabs, so a repository default falls back to its first local tab.

The File Search initial synchronization and `system:everything` controls now
reach new-page creation and read autocomplete. Hiding the suggestion does not
prevent entering that predicate manually. Other File Search presentation and
location controls are still assessed separately.

Notebook session save dialogs use the existing native text/warning/question
window: reserved-name warnings appear inline rather than as a second Qt warning
window. Append reports a missing destination/session as an error without creating
a notebook; saving a source notebook removed before acceptance reports an error.
Automatic GUI-session lifecycle history and legacy historical snapshot import
remain outside the manual notebook session menu implementation.

The network runtime now exposes request-scoped retry, domain scrub, gallery-token and five-second bandwidth override commands. Recent failures remain available after short requests finish (128 entries per daemon epoch, long text follows the reference's displayed prefix). These commands are being connected to the page controls; the existing current-job review remains separately scoped. See `oracle/fixtures/network_job_control.json`.

The default/fallback local search location is editable and consumed by native
blank-page creation and tag-domain fallback. Its native button opens the current
importable-domain tick list directly; the reference offers single-domain menu
shortcuts before that same multi-domain selector.

Manage Tags' write autocomplete now has storage counts, typed/ideal elevation,
parent and sibling rows, manual fetch, a scrollable suggestions list, multiline
paste and all six Tag Editing autocomplete preferences. Favourites and children now use the shared tabs. Logical multi-selection, batch activation, selected copy/search/relationship menus and local tag-display regeneration work across shared write inputs. Regeneration publishes recalculated display graphs and counts atomically; Qt queues a subsequent display-maintenance pass and shows its database job progress. Native regeneration currently waits on its writer without that job-progress panel.
Declining a multiline paste resumes the native line editor at the retained
cursor/selection. The shared write input uses Slint's native TextInput cursor/selection/IME
with a short multiline allowance during normal paste, retaining Qt's
raw newline draft text instead of standard Slint LineEdit's newline-to-space
conversion. Accepted clipboard tags preserve an existing text draft in both
clients. Undo/Redo uses history owned by each input, keeping a replacement paste
atomic, separating subsequent typing and invalidating redo on a fresh edit.
Cursor movement and Undo/Redo boundaries prevent later typing from merging
into an older command, and Delete and Backspace retain separate directions.
This avoids Slint's separate selection-deletion and insertion undo items. Undo
restores the pre-edit selection; redo restores that edit's saved post-edit
caret, while Qt can retain a later command's caret/selection at a redo boundary.
Same-value programmatic draft resets are not distinguished from live model
refreshes, so this remains a limitation of the partial shared-input assessment.
Platform widget appearance differs. Import additional-tags and whitelist fields now open a detached shared write-tag editor; their raw multiline fields remain available as well. Expanded
parent rows enter their originating child, matching Qt's logical-list selection.

File Search list heights and floating policy reach new-page presentation;
existing pages retain the values captured at construction, as in the reference.
Native list rows use the desktop client's 22-pixel text-row spacing rather than
Qt's platform font-metric size hint. Floating results share their highlighting,
scrolling and selection behavior with embedded results.
Read-list scroll bounds derive directly from the current model's row count;
highlight reveal is reapplied after row-count and viewport-height changes, so a
replaced list cannot retain the previous list's scroll extent. Native regression
source checks the dense selected mask, viewport bounds and rendered first/last
rows through the real selection callbacks. Literal-parent Qt replays show their
native owners before activation and separately assert hidden-owner rejection.

Subscription import-option clipboard commands preserve the reference custom-paste
callback, which replaces directly; the favourites custom-overwrite chooser and
favourites controls remain separate work. The exchange codec accepts all
eight native kinds, upgrades supported old versions through the legacy reader,
and preserves stored external-program definitions. Current and deleted location contexts are both retained during exchange.
Native presentation consumers still assess their domain filtering separately. PNG exchange is available in the typed codec; its subscription UI entry is
assessed separately. These remaining limits keep the broad exchange items partial.

The implicit search limit and explicit-limit sort-refresh controls now reach the
shared search engine and native search pages. Sort-refresh eligibility matches
the reference's supported system sorts and excludes all-known-file searches;
namespace/rating sorts and the other unsupported system sorts only reorder the
current subset. The executor's existing explicit-limit semantics are preserved.

The import tag child uses the shared write-input behavior and detached Apply/
Cancel transaction. Its lists and button layout differ from Qt's input-tags
modal dialog, and the parent still offers its existing raw multiline fields.
Shared write context menus now copy tags/counts/parents, toggle local decorations,
manage favourites/most-used with removal questions and launch new search/duplicate
pages. Relationship lookup and owned seeded sibling/parent editors now work across the
write inputs. Maintenance/admin actions and multiple-tag selection menus remain outstanding.
Per-widget file/tag-domain buttons now work; the multiple/deleted selector
offers the existing native advanced domain ticks outside advanced mode, so it
can preserve any chosen combined domain.

The options favourite-tag list uses a detached shared write-tag editor rather
than the reference page’s embedded list/input. Manual choices and pasted tags
only add; explicit removal deletes. Its accepted list waits for parent Apply,
and cancellation preserves both saved favourites and unrelated options drafts.

The native tab selector is a compact dropdown rather than Qt tab buttons.
Children and favourites use the real service and domain contexts; unknown
favourites remain selectable and zero-count known children remain in the list. Expanded-row viewport height uses native fixed row
pixels rather than Qt's font-metric character height.

Downloader cog actions now reach the daemon through request/epoch-scoped local
IPC; a stale menu cannot act on a replacement request. The automatic policy is
local to a page control, as in Qt, and is not an application setting. Rule edits
use native detached apply/cancel drafts. Native page controls also expose recent
failed-request text through show/copy, although the Python importer sidebars do
not currently call `SetError`; the shared error widget's Python consumer is the
parser fetch owner, whose hook is a separate slice. The native error dialog is a
scrollable window rather than Qt's critical message box. No explicit clear menu
item is added: `ClearError` belongs to the owner, while `ClearNetworkJob` keeps it.

The shared import-options overwrite and clipboard paths are connected to native
importer editors. Their clipboard errors use the native inline error presentation.
Favourite naming and overwrite semantics have reference recordings and model
replays; the favourites popup and durable save/edit/delete GUI remain pending,
so the broad favourites item is not yet complete.
Import-option tag filters now encode the reference whitelist/blacklist polarity
in every supported container field; the extended Qt recording covers both
polarities. This repair does not expand the favourites or overwrite editor scope.

Page-parser network error popups use native Rust failure diagnostics and response
text instead of Python traceback frames. Error ownership, show/copy, completion
retention and clearing on the next example request match the recorded Qt owner.

Raw parsing-data clipboard failures appear inline with **Problem loading!** rather
than opening Qt's critical message box. Paste feedback stays in the native status
line until the next request rather than using a temporary icon notification.
The raw preview matches Python JSON formatting and Unicode clipping; the existing
PyJson limits for duplicate object keys and lone UTF-16 surrogates still apply.
The native viewer's resize-recentering, checkerboard/greenscreen transparency,
and seek-bar height/hidden-height/nub-width preferences have real canvas
consumers. The unchecked transparency preference uses the native viewer's
existing dark canvas colour rather than the reference client's configurable
palette. Checkerboard tiles and greenscreen RGB values match the reference.
The recenter setting controls the native viewer's existing default zoom rules;
the reference's additional per-filetype zoom-lock policies remain separate gaps.
The seek-bar focus requirement now consumes native desktop activity, as described
below. Preview canvas and MPV-specific presentation preferences remain outside
these slices. A hidden-height value of None
hides the native bar completely when the pointer is away; Qt internally retains
a five-pixel ideal rectangle for its hidden widget. The recorder includes both
that rectangle and the actual Qt visibility decision.
File-log clipboard import errors use the log’s native acknowledgement panel
(or the downloader page’s error message for a closed-log menu) rather than Qt’s
clipboard parse-error message sequence. Imports preserve the reference’s first
source type, URL-class normalization, duplicate handling and immediate writes.
Selected-URL searches use the same exact-match OR predicates and local location;
opening the page does not explicitly raise the desktop window.

Login HTTP execution is implemented as a reusable NetEngine consumer with script
editor test controls and result review. Test runs use fresh cookie sessions while
copying request preferences and custom headers. Results now stream into the native list as each step finishes, before the next
wait/request, and can be reviewed while the run is active.
Script Run test now uses the recorded runtime domain prompt and remembered
credentials, preserving old results on either cancellation and clearing them only
at execution start. The script test now shares the native NetworkJobControl over
its isolated engine, including request-scoped cog commands and global bandwidth
rule editors. Explicit owner errors support show/copy/retention; Qt's script
owner does not infer these errors from failed requests. An owned Information/OK
notice precedes the final label update and re-enabling Run, including cancelled
and failed completions. Native notices omit Qt's platform icon/decoration. Help
opens the existing local Markdown documentation; Qt's missing-HTML online/build
guide chooser is recorded but remains Partial, with no native web fallback.
Login script and list parents remain Partial while those documentation and
broader child-editor boundaries remain incomplete. Native copy feedback
stays visible until the review closes. Domain-manager confirmed execution now saves/closes the draft then runs the selected
eligible queue through the shared persisted cookie store. Its progress/cancel
controls appear when the manager is reopened; it does not share the reference's
global login process monitor or automatically log in on ordinary downloader demand.
The manager now shows required-cookie login status and session/earliest-cookie
expiry, refreshes it from the shared store, and resets selected resolved sessions
after the reference confirmation. This reset is immediate and survives parent
Cancel, matching Qt ownership; configuration edits still wait for Apply.
Domain Add/change-script now uses an owned sequential native prompt window for
script, available example/custom domain, access, description and activation, with
the existing credential child. Its final description Cancel keeps the default,
while owner cancellation discards it. Reference no-op separator/current-script
choices, duplicate warnings, validity/delay resets and staged Delete are retained.
Login requests bypass request-admission bandwidth waiting while still accounting
usage and throttling response bodies, using ordinary cookies, custom headers,
redirect and retry behavior.
The executor waits the reference two seconds after successful steps and observes
cancellation during requests and waits. Session-cookie descriptions match the
reference; persistent-cookie result descriptions currently use raw expiry seconds.
Native POST form parameters are sorted on the wire, while the reference preserves
its dictionary order; previews sort them as the reference does. Domain cookie
lookup accepts a port on synthetic local fixtures; the reference cookie lookup
requires the bare domain. Unsupported non-VARIABLE/VETO imported response parser
kinds are preserved but ignored by the login executor. Network/cancellation outcomes
apply the reference four-hour domain delay, guarded by the script key; verification
errors set invalidity and successful login sets validity without altering activation.

The import-options favourites editor uses the native import-options window and
popup presentation. Menu actions, names, prompts, staged parent loading and
immediate profile persistence have reference recordings and native regression
coverage. The earlier pending favourites-popup limitation is resolved for these
editors. Subscription copy-options menus and the standalone defaults manager
still need the same favourites integration before the broad shared feature is
complete. External-program editing remains its separate existing gap.
Historical GUI-session autosaves now run alongside the manual notebook menus.
Legacy historical snapshot import remains deferred.

Startup sessions load before showing the native main window; the reference
defers its initial load by a quarter second. Blank, missing, last and named-session
outcomes, including bad-shutdown recovery choices, match the recorded reference.
Loading an empty saved tree retains the native single blank search page.
Source PNG exports use native SVG fonts and wrapping for their readable header;
the text placement and decorative icon differ from Qt, while the grayscale
carrier/header-height and compressed UTF-8 payload format are compatible. The
native export panel is an owned window rather than a modal Qt panel. Input PNGs
and payloads are bounded to 16 MiB; title and description are each bounded to 4096
characters. Successful exports remember the last directory; a failed write does
not change that preference.

The tags, ratings/locations, and notes hover enable switches and passive
bottom-right zoom/index background switch now have native consumers. Native
hover panels retain their existing layout and contents; their four passive
background copies are now configurable, as described below. The separate focus requirement now
consumes native desktop activity, as described below.
The passive index uses native text styling and palette rather than Qt font
metrics. Its text format, bottom-right three-pixel inset, and placement behind
media follow the reference. Preview and duplicate-filter hover preferences are
separate unclaimed controls.

Write-tag open-search and duplicate-page actions now have a main-window consumer
and real session/query contexts. The optional default-off main-window activation
setting is now imported and staged in Options. A real viewer hover middle-click
creates a single canonical-tag search with its original location and saved default
tag service. Its captured main incarnation and current file/canvas lifetime prevent
retained actions from dispatching through a successor's global launcher. The
owned batch consumer samples the setting once and requests activation for only
its first page, as Qt does. Windows/macOS/X11 use Winit's real focus/raise request
and active-window check; Wayland `focus_window` is unsupported by Winit, so this
control remains Partial with zero completion credit. Native multi-tag selection,
OR/multi-page viewer menus and activation from child manage/write tag lists are
also outside this slice. The new tag producer blocks the viewer's question,
warning, slideshow-period input and owned advanced-delete child; this does not
establish a general native modal policy for other detached dialogs. Headless
request counters do not prove an OS focus grant.

The retained viewer tag action compares a private Store-local file-ID token,
not a content digest. The token, canonical-tag membership and existing owner
guards are all required. The compile/lint API repairs preserve the full recorded
assertions and add zero completion credit; exact-source hosted validation remains
pending.

Application display name remains an existing Partial refinement, with zero new
credit: unchanged Apply now normalizes raw empty imported names, Cancel preserves
them, whitespace remains literal, and title refresh belongs to the current live
main binding. Qt updates QApplication's display name and resets every existing
top-level title; native child-window application identity and platform decoration
integration remain unfinished. The actual offscreen Qt fixture observes unchanged
child `windowTitle`/native title alongside the changed QApplication display name.


Native idle tracking covers input in every desktop window through the event-loop
handler. The reference also polls the operating system's global cursor position;
movement outside native application windows does not yet reset the mouse timer.

API idle activity uses a timestamp-only file shared with the GUI, independent of
the API database lock. The autosave monitor consumes it on its next timer tick;
its resolution is milliseconds. API activity is separate from user and mouse
activity, as in the reference.

An imported named startup session retains both its saved name and the native
live last-session identity. Its named snapshot shares no mutable importer-log
dependency with subsequent startup copies. Other imported saved sessions still
use the existing placeholder conversion for downloader pages; historical legacy
session backups remain deferred.
The native viewer now consumes the duration drag-blocking and drag cursor-hiding
preferences, cursor anchoring/touchscreen override and the independently scoped
idle cursor timer. Drag cursor hiding preserves the reference's blank cursor
after release until another movement; anchoring now uses the saved preference
instead of assuming ordinary unanchored movement. Wider touch and mouse-control
families remain independently scoped. Media Playback's animation start percentage
now stages and imports the old YAML fraction, preserving it on Cancel. Apply
normalizes the spinbox's truncated/clamped0–100 value while retaining concurrent
unrelated changes. Saving preserves the actual spinbox integer: typed29/57/58 save
0.29/0.57/0.58, while reopening truncates those floating values to28/56/57 in Qt.
Unchanged Apply writes the displayed value, and an explicit29 edit over raw0.29
still saves0.29. Fourteen actual staged control cases cover this boundary. Native
WebP/ugoira viewers and the existing archive/duplicate
filters seek their readers before the first decoded frame. As actually observed
in v688, the index uses the previous widget's frame count: fresh/cleared widgets
start at zero, and reused ones use `int((previous_count-1)*fraction)` before
installing the next metadata count. Zero/missing metadata becomes1 afterward.
An out-of-range initial request waits for an explicit seek rather than showing a
clamped wrong frame; stopping releases that blocked reader. Negative/overflow raw
fractions cannot be represented as a native unsigned frame index and therefore
remain non-admitted until explicit seeking or accepted normalization. MPV and Qt's
media-player reference consumers do not read this preference, so no percentage
seek is added to native MPV. Broader player/per-filetype admission and preview
animation controls remain Partial; this does not add GIF/APNG readers. Actual Qt
recording includes paused WebP/ugoira pixels, control staging and42 metadata cases.
Native reader/window regressions and two render artifacts are authored; execution
and image inspection remain hosted-validation work.

The large-session warning uses the native popup stack with the exact reference
text and once-per-boot allowance. Active weight is checked by the one-second
session monitor; the reference checks when its page-count menu becomes dirty.

Login step argument maps now have three independent extended-selection lists, as
in the reference. Native Add/Edit now asks the same sequential key/value text
questions, with remembered edit defaults, key-stage duplicate warnings and
Cancel/blank-key aborts. Blank values are accepted; dictionary precedence and
confirmed deletion remain unchanged. Warnings use the native inline error text. The scrollable native body keeps its footer visible.

Subscription import-options favourites have reference menu actions and overwrite
semantics through the native shared editors. Their warnings use the existing
native information panel, and their popup style follows the native theme. Global
import-options default management and external-program command editing still have
separate incomplete coverage; this does not complete those broader controls.

Login global cookie requirements remain editable through an owned child list;
step cookie requirements now use the reference's embedded list with direct
Add/Edit/Delete and independent selection. Both use immediate sequential
**edit cookie name** and **edit match** dialogs.
Cancel at either stage retains the whole original pair, and edit dialogs preload
the original matchers. The reference also embeds its global script list;
the native script editor still opens that list in an owned child Window. Independent matcher objects with
identical descriptions remain distinct, as in Python. Explicit matcher edits
canonicalize their unused auxiliary matcher values. The three argument-list topology
and selection gap is closed; example-domain add/edit/delete and the reference
default/description-cancellation rules are implemented. The step list's confirmed
bulk deletion, sorted selection, direct matcher routing and owner Cancel are
recorded by `oracle/record_login_step_cookies.py`; script-list topology remains
a separate boundary. This parent workflow improvement receives no leaf credit.
Startup recovery uses the native session-question window and a native GUI running
marker rather than the reference controller's process marker. Choosing blank
keeps the configured startup name for the next boot. Native importer workers
start only after the recovery choice resolves.
Search-log exchange follows the current Qt duplicate dialog's early return for
its “add all urls, even duplicates” button, despite that label suggesting an
import. Invalid URL text remains an unprocessed gallery seed, as in the
reference; clipboard access and malformed PNG carriers get an acknowledgement
window. Native duplicate/continuation questions use owned nonmodal windows
instead of blocking Qt dialogs, and Escape explicitly cancels pending import.
PNG export uses the shared native title/summary/description/width panel and its
bounded grayscale carrier. Complete page-object JSON excludes runtime run tokens
and force-next-page flags, as the reference serialiser does; set ordering is
stable in the native output. Whole-log exchange dialogs belong to the main
window, while an open log owns and closes its own children.
Seek-bar and hover focus requirements now reach the shared winit native activity
observer without installing another backend handler. Hover focus preserves the
reference's transient no-active-window exception for panels already raised,
while suppressing new raises and hiding panels when another application window
is active. Native hover content/layout and the reference's menu/dominant-hover
interaction rules retain their existing differences; the implemented focus
preference applies to all four existing native hover panels. Focus callbacks use
weak viewer handles and do not keep closed components alive.

Example-domain text/access/description questions share one native staged window;
the reference opens separate quick-entry dialogs. Their defaults, duplicate checks,
blank constraints, accepted values and the final-description Cancel behavior match.
The script editor keeps a visible test-domain field instead of prompting on every
run, and test results are delivered at the end of execution. Those presentation and
streaming differences keep the broad script page short of full parity.

Subscription quality review and CSV read durable query queues asynchronously,
with the reference's count and percentage formatting. CSV deliberately uses
raw comma-separated names and has no header or quoting. Native information and
worker errors appear in the edit window's acknowledgement panel rather than a
Qt information/global exception dialog. A disappeared saved queue is reported
as unavailable; the reference DB layer wraps that missing-object error as a
DBException. Closing the native editor stops polling and prevents a late
clipboard publication; cancellation is checked between queue reads.

The network boot pause preference follows the reference’s direct menu toggle rather than introducing an Options control. Its startup helper only sets the live pause when enabled; a disabled preference preserves any existing live pause. GUI startup applies it before daemon startup, and standalone `hydrus serve` applies it before constructing API/download workers. An attached daemon belongs to an already-booted GUI, so restarting it preserves live Resume. The oracle records actual Qt menu triggers and option serialization, then executes the actual ClientController boot conditional in isolation; native tests exercise durable reopen and real loopback network requests.

The Tag Editing service-listbook and three storage-list decoration defaults now
reach Manage Tags; the service navigator also reaches sibling and parent editors.
These are opening defaults independent of write-autocomplete decorations. Native
service tabs and list rows use Slint geometry. Inherited parent ordering follows
natural tag order; Qt's inherited-parent collection does not specify relative
order. Existing Manage Tags differences remain: multiple stored-tag selection and its
full context menu are not implemented, and remote service petition dialogs are outside this
local-service slice. Not covered by a replay: a tag whose mappings were all removed, in the write autocomplete's filter of tags the service has, and the " *" on a tab after a staged tag is undone. Manage Tags has tabs for local tag services only: the
reference's tag repository tabs are missing, so a default service tab naming a
repository opens hydrus-rs's first tab. The four preference leaves do not claim those parent
workflow gaps complete.

The default gallery-source Options control checks the installed URL classes,
API conversions and actual parser definitions. As in the reference, nested GUGs
skip missing members and an empty nested source is functional. Native additionally
rejects cyclic imported nesting to keep selection bounded. Category selection
reuses one owned chooser window for the second list; the reference opens a second
quick dialog. Existing gallery-page and subscription source controls retain their
previous presentation; this slice implements the Options default and verifies its
saved value reaches those consumers.

Options' import-options manager uses a child window with three expandable lists
rather than embedding those lists directly in the main Options page. Informational
messages, reset choices and confirmation questions appear within that child;
HTML help opens the online import-options manual. Its default editors inherit
only less-specific contexts, while importer buttons retain their existing lists.
The reference currently raises a tuple-unpack error for single-profile deletion;
native asks the intended named-profile confirmation and safely deletes after Yes,
so that original delete entry remains partial. Resetting profiles refreshes the
native visible list immediately; the reference updates its manager but leaves the
old list visible until reopening. The paste menu preserves the reference's current
label-to-handler mapping (merge-paste invokes replace, fill-in-gaps-paste invokes
merge, replace-paste invokes fill). Existing import-options editor limitations,
including program-command editing/execution, remain as described above.

Closing-focus preferences now preserve the viewer's original page identity and
exit file, including a hidden undoable source. Replacing the session destroys
that weak source; closing its viewer then leaves replacement pages alone, while
the separate debug preference can still activate the weak main window. Native
activation uses winit's desktop focus request instead of Qt's activateWindow;
headless regression observes actual activation attempts without replacing that
request. The reference's separate advanced and debug notifications remain
separate, so enabling both can request activation twice. Existing viewer
shortcut/menu differences remain outside these ordinary close preferences.

Regex matcher favourites use a dedicated “favourites” popup button, containing the same submenu entries and copy/manage behavior as the reference RegexInput’s combined regex button. Existing regex help/components controls remain separate. The clipboard instruction is enabled but copies nothing, matching the actual Qt action. Favourite validity remains advisory, and the shared manager accepts fragments; its Apply persists global choices independently of accepting the enclosing matcher.

The Options favourites editor already supplied sorted CRUD and typed staging.
Its row input now also offers the recorded read-only saved-favourites chooser,
without recursive management or input replacement. All existing native callers
provide saved preferences and owner validity explicitly; the public three-argument
open API retains its supplied-value default. Hidden/retired owners reject child
opening/actions. Regex, shortcut and routing children block each other's launches,
and an open regex child blocks Options Apply and page/search navigation. Empty descriptions are
rejected with the recorded EnterText message, while whitespace and invalid regex
fragments remain permitted. Native row editing combines phrase and description
in one inline panel instead of Qt's sequential dialogs; Cancel discards both.
The reference editor has no import action. Existing help/component menus and
broader regex workflows remain Partial. `regex_options_editor.json` records actual
RegexPanel staging, nested-input saved choices, both row-input cancellations,
duplicate warning, Edit and confirmed extended Delete; authored native replay
reaches the actual saved StringMatchWindow menu and Store reopen. No local Rust
execution or canonical inventory promotion is part of this slice.

Passive tags, file-information, ratings/locations and notes copies now consume
all four background preferences independently of popup and focus settings.
They paint before the media, preserving occlusion and the reference's notes
origin dependency on the top-right copy. Their texts are the reference's
(the file-information copy puts the zoom second, as `_GetInfoString` does) and
they land within a few pixels of the reference's; native fonts and rating
layout remain in use, so glyph metrics differ by a few pixels. Preview-window passive
copies and hover menu/dominance rules remain separate gaps. The already-supported
index background preference is unchanged by these four controls.

The new-page chooser domain checkboxes and their consumers now follow the
reference's two-domain combined-location rule and independent position choices.
Both clients show at most nine file-search entries; extra entries are omitted,
so top placement can keep combined domains or storage available in a large
service registry. The native chooser remains the existing in-window number pad
rather than a separate Qt dialog; this slice adds no petitions-menu behavior.

The sibling connecting string now persists, migrates from legacy options and
reaches native Manage Tags and shared write-tag labels. The related Qt connector
fade and separate connector namespace-colour options remain unimplemented:
native rows still use a single namespace colour for the full label. This text
control does not complete the broader tag-presentation parent.

The subscription failure budget follows the reference's outer exception boundary;
an Error file status alone does not spend the budget. Native FFmpeg-no-output
imports now retain the typed DataMissing identity through the handled-file result.
The native StoreError set has no general Python DBException/DataMissing wrapper;
additional native outer DataMissing producers must preserve that identity when
implemented. Unrelated existing inner import/veto throttle differences remain.

The v688 URL-class links auto-fill button currently finds candidates but applies none: STATICLinkURLClassesAndParsers returns only previously unlinked keys, while EditURLClassLinksPanel applies replacements only among already-linked rows. The actual Qt recorder confirms empty, partly linked and installed cases; the installed case disables the button. Hydrus-rs reproduces that boundary and adds the reference’s real API/redirect pair review, including converter failure handling and readonly sorting. Existing native validation still rejects saving newly authored associations to unresolved API converters. Native parser links retain their existing explicit chooser rather than Qt’s per-row modal selector.

The GUI Pages close-all confirmation preference now uses the native inline
confirmation area for the reference's exact ordinary and notebook questions.
The history-limit control and search-focus-on-switch preference reach the
existing history menu and all five current text-input sidebars. Reference
history menus additionally bold their newest entry; the native menu keeps its
existing common item styling. Out-of-range values supplied to the
native options model are clamped to 1–1000, matching the reference spinboxes
and keeping stored limits inside the visible bounds.

Cursor autohide now acts on native cursor visibility through winit and retains
the same Slint canvas cursor during redraws. Its owner uses the shared desktop
input/focus routes and an owned Slint timer. The pinned Slint 1.18 popup stack
supplies actual open/close/cancel state for viewer menus; synchronous native
popup execution blocks timer dispatch until the menu returns; the actual show
return starts a fresh wait so that elapsed menu time cannot hide the cursor
immediately after closing. Native hover and
volume controls remain eligible for the ordinary pointer instead of hiding it
while their popup content is being used. Backend-specific MPV widget dragging remains a separate gap.


The parser-link chooser follows the recorded Qt order, current selection,
separator no-op, and clear confirmation. Its native detached window has a
single-column table rather than Qt’s list widget; the no-parsers warning appears
in the owner’s error area with the exact reference text. Neither presentation
changes the persisted association or its live downloader consumer.

The no-selection tag computation limit now reaches actual search-page tag rows
and captions, with typed persistence and legacy import. It limits sorted
thumbnail items before collection members are flattened, as Qt does; selected
items remain uncapped. Native software-rendered sidebar regressions replay
recorded zero, nullable and finite limits, including Options Apply/Cancel and
page reopening. Other tag-presentation and tag-list menu differences remain
unchanged; this completes only the original computation-limit preference leaf.

Domain mask mode, match tester, normalized result, subdomain enabled states,
and per-item Add/Edit/Delete queues follow the recorded Qt owner. Native entry
and counted confirmation dialogs reuse SessionDialog. Regex components and
favourites use dedicated buttons rather than the reference’s combined menu;
both copy to the clipboard without inserting into the entry, and favourites
Apply persists globally even if the domain entry is later cancelled. The five URL preview values use native read-only text
controls rather than Qt read-only line edits, with the recorded output values
and invalid-example retention behavior.

The namespace sorting queue opens as an Options-owned child window rather than
an embedded Qt queue. Its text, advanced tag-view and delete questions appear
in that window rather than separate modal dialogs; they retain the reference's
question strings, answers, escaping, cancellation and ordered output. Options
Apply is blocked while the editor is open, and closing Options cancels its draft
and invalidates retained editor callbacks.

Animation loop metadata and the four top-hover zoom-switch policies are now
consumed by native viewer/filter playback. This does not add players for formats
whose backend is absent: mpv-backed playback still requires libmpv, and the
native animation decoder supports WebP and ugoira. GIF/APNG finite loop metadata
is honored by the existing mpv consumer. The configured hover switch is frozen
at viewer construction, matching the reference button callback; reopening a
viewer uses a newly applied choice. Backend error reporting and player-specific
Options controls remain separate gaps.

The two advanced tag-list display defaults now reach real native page sidebars
and media viewers, preserving their opening modes and the reference's raw,
display and independently filtered tag sets. The recorded all-known-tags storage
lists show raw spelling without sibling/parent decorations, and native follows
that boundary. Existing tag-list context-menu switching and richer service-specific
storage-list decorations remain separate gaps. These two dropdown leaves do not
complete the broader Tag Presentation parent.

File sorts now preserve independent tag contexts and use their selected service
for namespace and number-of-tags keys, including fallback sorting and collection
keys. This backend boundary is recorded by `sort_cogs.json`; the Options-owned
cogs now edit both contexts transactionally. Their two-level native popups
use the reference service groups, separators, checks and advanced-view order.
They edit each sort independently and preserve its full saved context metadata.
The page-level sort and collect cogs now reach actual sorting and grouping,
recorded through a real Qt sidebar and media panel in
`sidebar_sort_collect_cogs.json`. Default Collect’s service cog stages the full
independent context through Options Apply/Cancel and reopening. Native cogs use
a shared grouped popup rather than Qt widgets; they open through normal button
activation, and refresh checks before every popup. The two service-menu rows are
excluded menu nodes, not completion-count leaves. This slice claims only the
concrete namespace advanced-display action; broader search/sidebar and Options
sort/collect parents remain Partial. Repository metadata is offered by the menu
without implementing remote repository work.

The sidebar tag-display action is validated within this finite scope at
`9f6397368`. All twelve namespace cases in the existing fixture yield
the same media ordering across display modes within each service. The recording
therefore proves those recorded results and context preservation, without
discriminating the effects of display filters. The native consumer routes single
media and multiple media modes to their respective stored filters. Actual Qt
menu grabs are painted QMenu trees with intercepted popup presentation, so they
do not establish displayed popup placement or physical OS menu behavior. Broader
service/collect/Default Collect menus and sidebar parents gain no credit from
this one-leaf follow-up. Full Linux and fresh independent native review passed.
Evidence (checkpoint `9f6397368`, in git history before 2026-10-08).

Command-palette preferences and snapshot-based provider/queue models are now
present, with fresh Qt recordings. The Options editor now stages and persists these
settings and migrates legacy preferences. The native Ctrl+P window now queries
and launches pages, history, favourites and the supported native main/media menu
actions. Media results carry an action snapshot and refuse to mutate a different
page or changed selection. The palette closes on native focus loss through the
shared focus observer. The calculator now parses the reference's closed numeric
language, including all its callable names (commas remain forbidden by the
reference, so two-argument calls produce no result). Native math functions can
differ in their final floating-point bit, particularly gamma/lgamma and Windows
atanh. Cross-platform fixture assertions permit at most four ULPs or four relative
machine epsilons only for finite nonzero exp/log, trig/inverse-trig, hyperbolic,
erf/erfc and gamma/lgamma outputs, retaining the float result type and sign.
Zeros, special values/infinite inputs, integer results, errors and ordinary
arithmetic display strings remain exact. This tolerance verifies bounded numerical
semantics and does not claim identical platform-independent display strings or
promote the partial calculator. Expressions
requiring huge intermediate powers or conversion of enormous integers to floats
have bounded native evaluation. The native palette uses plain matched text
rather than Qt's rich-text emphasis and result icons; native menus retain their
existing unavailable commands. These boundaries keep the whole-palette entry
partial while its concrete preference and provider-order controls have consumers.

Shared write autocomplete now records and implements result keyboard wrap,
reversible ranges, physical-row page jumps and selected clipboard output. Native
result rows gain focus on click; the editor retains its own selection/clipboard
engine. Shared search autocomplete tabs/OR controls and asynchronous loading
remain separate workflows; this keyboard slice does not promote their parent
coverage entries.

Write-autocomplete result deselection and reversible mouse ranges now share the
reference's add/remove mode, including inherited rows and retained drafts. The
native result list uses a persistent pointer surface across refreshes. The recorded mouse paths
cover displayed rows; continuous dragging outside the viewport is not covered
by this recording.

Viewing-statistic context-menu style and canvas selection now have native Options
controls and real menu/search/sort consumers, backed by
`oracle/fixtures/viewing_statistics_options.json`. The actual media viewer,
archive/delete filter and duplicate filter now own recorded viewing intervals,
with reference minimum/cap controls, filter switches, live policy reads,
cap-before-minimum arithmetic and latest-start preservation across overlapping
canvases. Duration fields retain the reference's float-to-millisecond truncation
at opening/Apply. Native recording commits at interval boundaries rather than
buffering Qt's60-second flush; the explicit Client API count/viewtime path keeps
its existing semantics. Preview statistics imported or supplied by the API can
still participate in the menu/canvas selection alongside native preview intervals.
The new main-page preview displays decoded stills/posters and consumes the separate
preview minimum/maximum fields, with the same cap-before-minimum and duration-times-five
policy. Successful raster presentation accepts the original request timestamp;
unrenderable files and loading placeholders are rejected rather than counted as
views. Qt accepts media before its player/decoder renders. The native canvas does
not yet reproduce preview embed/external buttons, interactive zoom/pan,
hovers or rating controls. These broader preview parents remain Partial. Owned
page/request generations retire late decoded frames and rebound-window callbacks;
hidden/cleared media and accepted client close finish once. Actual Qt boundary
recording and authored display/store regressions are in `preview_viewing_intervals`. The still/poster decoder uses a lazy
two-worker pool with one coalesced queued request and bounded replies, preserving
the existing held-decode successor behavior. Close drops queued decoder snapshots;
idle workers retain only Weak Store references and active synchronous decodes
release their Store before replying. Native coalescing/timestamp and resource
retirement regressions are authored for hosted CI; no local Rust execution.

Read-search favourites and children now reach actual page predicates, queries,
shared settings and restored contexts. Their selector is a native dropdown
rather than Qt's notebook header. Children fetch synchronously from the native
snapshot; Qt schedules work/publish with stale-domain checks. This slice records
the typing/tab-switch pending state separately from final query results. Read
result multi-selection/context menus, interactive OR construction and advanced
OR input remain distinct gaps, so the search-autocomplete parent stays partial.

Automatic domain login now runs before downloader connection admission and uses
the shared persisted session cookies. Its crash-safe per-store file lease spans independently opened GUI/daemon engines
and real manual/forced login attempts. Owner identity and cancellation are
persisted without a global mutable registry; stale crash metadata is ignored
when the file lease is free. The native domain manager monitors and cancels
this live owner directly instead of showing the reference JobStatus popup.
A triggering downloader cancellation leaves its engine-owned login alive, while
process cancellation stops later steps and records the reference four-hour delay.
Invalid ordinary requests wait 60 seconds; subscriptions retain the exact
reference cancellation note.

Files and Trash confirmation preferences now reach thumbnail and viewer local
file operations. Deleting files opens the reference's "Delete files?" dialog in
the simple mode too (#187): with one possible action the dialog shows that
action's label alone, with several the list to choose from, and the reason
panel is hidden. What the simple dialog does not offer (as the reference's):
permanent deletion of files not in the trash, and deletion without a record.
Not ported: the reference also lets the simple dialog delete the client's
update files and petition files from file repositories (hydrus-rs has neither).
The Cancel button of the reference's dialog (a `DialogEdit`) is the Cancel here.
Advanced local-domain, trash and physical/clean deletion now uses the action and
reason picker with the ordered reason queue and remembered accepted choices.
Remote repository/IPFS actions are outside this local dialog. Copy/move-domain
confirmation controls are not yet connected. Undelete currently restores immediately.

Read-search OR construction, rewind and cancel now have native consumers. The empty-OR and advanced Boolean child editors are now implemented.
The shared read autocomplete remains partial: multiple selection, read context
menus and asynchronous fetch publication are assessed separately. The native
rewind/cancel controls use text buttons rather than Qt's icon buttons.

The OR child keeps the opening file/tag domains; it does not yet embed Qt's
domain chooser and favourite-search cog. Shared read selection/context menus and
asynchronous fetch publication remain partial. The advanced editor supports the
existing native system-parser vocabulary, rejects negated system terms as Qt
does, and limits Boolean distribution to 4,096 clauses to avoid an exponential
allocation. System-predicate editors reuse the existing shared native opener;
the OR owner cancels them on close. Native layouts and text controls differ from
Qt's notebook and icon controls. These additions do not promote the complete
read-autocomplete or OR parent workflows.

System selections in main read and basic OR input now preserve activation
Shift and use the same OR construction broadcast as tags. The executed actual
Qt activation recording covers both consumers, accepted recents after outer
Cancel, history-free drafts and real query counts. Authored model/native
regression execution remains pending hosted CI.

Manage Tags deleted-mapping counts and the global show/hide preference now reach
existing local-service panels, including staged changes and persisted reopening.
Other open native owners observe a toggle within 200 ms, rather than Qt's queued
notification. Native uses a labelled show/hide button instead of the reference
eye icon. Repository Manage Tags panels and their petition/pend action choices
remain an inherited gap; this checkpoint does not claim that parent complete.

The native Incremental Tagging child uses the existing local-service Manage Tags
consumer. Repository panels, repository pend/petition choices and parent-level
uncommitted-change confirmation remain separate inherited Manage Tags gaps.
Reference numeric controls and additive per-file behavior are retained; native
rejects out-of-range callback values without changing the preview. Initial-start
inference now uses the reference Unicode15.1 decimal values and ASCII-run numeric
sort keys, including mixed-script digits and skipped negative subtags. The actual
Qt panel fails to open when its initial integer exceeds signed 32-bit range,
and Python rejects raw previews above its configured integer-digit limit. Native
retains a usable value: it clamps large decimal values to 10,000,000 and correctly
reads long leading-zero values. This intentional difference is recorded in
`incremental_number_boundaries.json`; synthetic previews above the 1,024-character
stored-tag limit are injected only into media tag managers, never written to DB.
The ordinary tag-selection parent remains independently
assessed; these two features do not complete it. Adding a fresh tag then removing
it now retains a staged deleted mapping, matching Qt instead of treating that
sequence as an unchanged draft.


Frame locations: the complete imported table and geometry editor persist all
fields, but placement consumers currently use remembered size/position and
maximised/fullscreen for the main window, media viewer and Options window. Existing named dialog owners also use their wired frame keys. Default gravity
and parent/centre positioning now reach those owners too (see "Options kept but
not used"); pointer positioning remains incomplete; the
broader frame/table/editor coverage remains Partial.
`audit-options-geometry` is tagged now that the ordinary dialogs all end
through the shared `Dialog` helper (`crates/hydrus-gui/src/dialog.rs`), as
the owner decided (#154); `FRAME_COVERAGE` in `tests/gui/dialog_sweep.rs`
maps each frame the options' frame locations list offers to the tests that
drive its windows against the recordings. What is proved: the main window, the media viewer, the
Options window and the fourteen windows with frame keys of their own open by
their frames and keep them as the reference's do (`shell_geometry.rs`,
`options_gui_frames.rs`, `frame_geometry.rs`, replaying `frame_state.json`
and `frame_placement.json`; `tests/model/frame_save.rs` and
`frame_placement.rs` for the arithmetic; `window_rescue.rs` for the
off-screen rescue on open). Every other window opens by the ordinary
dialogs' frame (`regular_dialog`). Those that end through the helper keep it
as the reference's `DialogThatResizes` and `FrameThatResizes` do
(`regular_dialog.rs`, replaying `regular_dialog.json`): so far "choose
distance", "edit multiple location", "force filetypes", and the tag
summary, merge options, checker options, import options overwrite, OR
predicate, favourite searches and favourite search, shortcut set and
command, external command and call, media view options, tag filter,
incremental tagging, open-externally calls, export to png(s), login step,
edit service and manage services, tag siblings and parents, simple
downloader formulae, manage tag display and search, manage downloader
display, manage url classes and gallery url generators with their
definition editors, manage parsers, regex favourites, manage logins with
its credentials editor, manage login scripts, manage http headers with
its value editor, edit api access permissions, the API request wait, edit
import and export folders with their folder editors, a file or search log
opened from a dialog or as a folder's copy, edit import options with its
external program entry, the metadata migration routers, router and
source/destination editors, database locations with its max size and run
time editors, a rating's "edit value", edit rules with a rule's and a
comparator's editors, the predicate editor, a string processor's
processing step, the simple downloader's formula editor and manage
granularity (dialogs: kept when applied; the request wait's, a dialog's
log's, database locations' and manage granularity's close is their OK, as
a `DialogNullipotent`'s); by frame keys of their own, as the reference's
are: the string processor, a string match, the string converter and its
conversion editor, a formula and its rule editor, a parser's editor, a
login script and its credential definition editor
(`deeply_nested_dialog`), the parser picker and the advanced delete files
dialog (`quick_select_dialog`) and the frame location editor
(`quick_entry_dialog`), each kept by its own frame when applied; manage
ratings and the Client API keys (an old `ClientGUIDialogs.Dialog` the
reference doesn't size, and a panel of review services there), which end
through it keeping no frame; review services, a frame with its own
`review_services`, kept as it closes; and help > about, tag display sync, detailed file
metadata, migrate tags, the auto-resolution review, the login test
result, file maintenance, bandwidth, network jobs, the vacuum review,
review files to import, "what is this object?", review session cookies
and a session's cookies (frames: kept a moment after a move or resize;
a session's cookies keep hydrus-rs's own apply, which saves them and
closes the frame, keeping nothing more). Each of these is driven as a
user opens it in `tests/gui/dialog_sweep.rs`, which each later batch
extends: a dialog ended by a real Escape, its cancel and its apply (a
`DialogNullipotent` replaying the recording's own cases: its close button
its OK, its window's close and Escape keeping nothing), a frame resized
and then ended by its close button, its window's close and a real Escape.
Four are not swept there: a log opened from a page keeps its own frame
(`frame_geometry.rs`); "set time to run" is swept only for Escape and its
cancel, since its apply starts a real rebalance
(`database_locations_menu.rs` drives that); manage granularity, whose
job runs on a real database (`database_locations_menu.rs`); and review
services, whose frame `frame_geometry.rs` proves. The other frame keys'
dialogs replay `regular_dialog.json`'s `DialogEdit` cases on their own
keys (the recording has `regular_dialog`'s; the reference's `DialogEdit`
keeps whichever key it was given the same way). There too, a
question or inline editor within a dialog takes Escape first and a modal
child (the reference's) holds it, the dialog staying open (in a frame: the
questions of migrate tags, the vacuum review, bandwidth, file maintenance
(its add question too), review files to import ("Remove them?") and the
auto-resolution review answered no, file maintenance's information
dismissed; migrate tags waiting on its tag filter, bandwidth and network
jobs on their rules editors, review files to import on its import options
and filename tagging). Closing file maintenance while an "add job" write
is still queued behind the database writer cancels that write (the window's
retirement stops it inside the writer's transaction); the reference's
`AsyncQtJob` would finish it. The login test result is swept from where
the login script editor opens it (`open_result`), since reaching it from
the menus needs a live login site; the menu path is proved in
`login_workflows.rs`. The last of them (batch 6) are on it too: the
date-time editor and the bandwidth rules editor (dialogs; the rules
editor's apply keeps its frame once its rules are saved, on the review's
worker: if its owner closes while that save is still queued, the editor
closes as a cancel and the save is still written, where the reference's
save is synchronous and done before anything else can close it), a downloader
export (a `DialogNullipotent`: its button its OK) and import (a frame), a
held job's modal dialog (a `DialogNullipotent`: its close button and its
job finishing its OK, Escape its cancel, each asking the job first as
`UserIsOKToCancel`), the input tags window (the reference's `DialogInputTags`,
which keeps no frame), and export files, file history and review your fate
(frames with keys of their own, kept as they close). hydrus-rs has no
"edit additional tags" window for a subscription. Keeping `regular_dialog`
matters only once the frame is set to remember a size or place in
Options > gui > frame locations (by default it remembers neither). Escape,
which the helper owns, cancels these dialogs and closes the frames. Every
window with a frame of its own that is a dialog (manage subscriptions, edit
subscription, manage tags, URLs, times and notes, the import's filename
tagging, and the choice dialogs' `quick_select_dialog` and
`quick_yesno_dialog`) also ends through it (manage notes refusing a cancel
with changes until the user says to discard them), and so does the viewer's
manage tags frame, which keeps its frame as it closes, as the other frames
with keys of their own do. Manage tags' apply stays open, saying so, when
its changes can't be written (the reference's `DialogManage` shows the error
and closes); so do manage notes, URLs and times. Manage tags with changes
staged asks before a cancel, Escape or its window's close discards them, as
the reference's `UserIsOKToCancel`, on its own overlay rather than a
separate yes/no dialog (which takes the place of a question already up).
While a dialog's modal child (the reference's) is open, neither Escape nor
the dialog's own window close ends it (manage times under its date-time
editor, merge options under its tag filter, the OR editor under a nested
one, simple formulae under an export, and the rest in `dialog_sweep.rs`); its
own cancel button still ends it and the child together, which Qt's
modality would not let the user press. A question or inline editor up
within a window (a yes/no, a row being edited, a chooser, a notice) is the
reference's own modal dialog: Escape and the window's close both answer it
no or close it first, and only the next one ends the window. The url
classes list asks before a cancel discards anything added, edited,
imported or deleted, as the reference's `UserIsOKToCancel` (whatever the
list then holds); the gallery url generators never ask, as there. A
session's cookies, which hydrus-rs edits as a draft until applied, ask
before a cancel, Escape or the window's close discards changes; the
reference's frame edits the cookie jar at once, so has nothing to ask
about. The API request wait holds the Client API keys window it was opened
from, as the reference's modal wait does. A dialog's own messages and questions (the reference's
`ShowWarning`, `ShowInformation` and `GetYesNo` over it: database
locations' warnings and its "remove" and "clear thumbnails" questions,
the rules editors' import and export messages, a string processor's and
a formula's import messages) open as message or question windows it
waits on, as on the reference's modal ones; other dialogs' are still
opened apart from them. Manage ratings' "edit value" editor holds it, as
the reference's modal one: its ratings, copy, paste, apply and cancel do
nothing until that closes. A dialog ended by its own buttons while it
holds a window it opened (its own messages and questions, manage ratings'
"edit value", the folders' logs and editors) ends that window with it, so
nothing it held outlives it: a dialog on the helper asking nothing (as Qt
takes a modal child with its parent, its own questions and held windows
with it), any other window by its own close. A menu open in
a window (a favourites menu, a log's or a subscription's menu) takes
Escape first and closes, and once it is dismissed the keys come back to
the window, so Escape then reaches the dialog. No migrated dialog yet has a panel check that refuses an apply
(the helper leaves such a dialog open and keeps nothing, as the recording's
vetoed apply does).
The windows that end through the helper are fitted to the screens once
shown (`GetSafePosition` on their wanted place, then the top-left slide),
since winit knows the screens only then: for an instant one may show at its
unfitted place. A window that places itself (the command palette) is not
fitted. The slide keeps a window inside its display's whole geometry, where
the reference keeps it inside the display's work area (`availableGeometry`,
less panels and docks), which winit doesn't give. A maximised or fullscreen
dialog isn't moved by its fit (the reference moves it before maximising; a
move after can take the maximise back on X11), so its restored place is the
unfitted one. A window kept hidden for over a minute after it is made is
never fitted. The recording has one screen, so fitting across several
screens is worked from the reference's code, not recorded. The rescue message's points are written `(x, y)` rather than as Qt's
`QPoint` reprs. A window's place can't be seen in the headless tests (the
software window has none), so places are proved through the arithmetic
(`tests/model/regular_dialog.rs` replays every recorded opening, the
off-screen main window ones included) and through where the real window was
told to go (`windows::fitted_at`, with the recording's screens given to
`windows::set_screens`); a headless main window can't be moved off the
screens, so the parent-relative rescues are proved only by the arithmetic.
A closing window saves as `SaveTLWSizeAndPosition` does (see GUI.md): the
main window as it closes and again a quarter second to half a second after
it moves, resizes or maximises (the reference's frames use a tenth of a
second); the viewer and the other frames only as they close (the
reference's also a moment after each move or resize, which comes to the
same unless the client dies with one open); dialogs when applied.
A window's frame position is its outer
position as winit reports it, which a Wayland compositor does not tell, and
the display it is on is winit's current monitor; with no monitor list
(software-backed windows) the earlier size and place rule is used alone.
The minimum size the reference sets on an opening window (the smaller of
240 and its size) isn't set.
The real Options lifecycle does not retain incidental resize/move geometry on
Cancel/X or unchanged Apply: the accepted-dialog geometry save occurs before
the GUI page commits its captured frame table. Native retains the same final
Options-frame values, including explicit own-frame resets, as recorded in
`options_geometry_lifecycle.json`.

Service review trash deletion delegates physical unlinking to the existing
deferred-delete worker and preserves its delete-lock behaviour. The recorded
rating warning about restarting media views is retained: review counts reopen
from the database immediately, while cached media ratings refresh through their
existing viewer/page lifecycle. The service review parent remains partial;
this slice covers only the two local bulk-maintenance leaves.


Tag-banner editors use RGBA spin boxes with swatches instead of Qt's alpha-colour
picker, and owned inline namespace questions instead of three separate text-entry
dialogs. The colour-picker and deeper child-window hierarchy remain partial.
Generator colours affect thumbnails only, as in Qt; the viewer title uses its
normal information text colour. Repeated namespace rows retain their existing
summary semantics; Unicode decimal numeric collapse is now supported. Authored
native owner/consumer regressions and rendered PNGs await hosted CI.


Deleted-file-record review uses an owned two-stage inline confirmation in place
of Qt's two modal questions. It retains exact messages/labels and the reference
trash-history exception. Clearing records does not unlink bytes or cancel the
physical-delete queue; it changes future import recognition through the existing
content lifecycle. No broad service-review parent completion is claimed.

Human text sort keys now mirror Qt's two separate steps: split ASCII digit runs,
then convert every complete decimal chunk, including Unicode scripts, to an
integer. Empty chunks and decimal zero share the same tuple. Banner previews
therefore place fullwidth numeric subtags before alphabetic ones while retaining
the reference's mixed ASCII/Unicode chunk ordering; the existing40-state exact
banner replay remains unchanged. A fresh live Qt preview recording covers eight
Unicode/mixed-script/zero boundaries and four sort-key equalities.

The rating configuration example uses the existing native star/counter graphics
and an owned inline counter-value prompt rather than a Qt modal child. Thumbnail
and media-viewer samples use their actual typed sizing preferences. Preview and
dialog samples now read their own saved preferences, also imported from the
reference. Manage Ratings consumes the dialog sizes, integer pixel truncation,
outline scaling and dynamic counter widths. Options exposes all four independent
controls with the actual bounds and two decimal places; Qt's documented icon /
counter ratio clamp is disabled in the reference, so no ratio clamp is applied.
The native preview canvas remains absent, keeping both preview-size leaves
Partial. The Ratings Options style selector and live example panel remain
unimplemented; broader Ratings Options and service parents remain Partial. Named SVG rendering is described with the local service management entry. Numerical examples retain the reference opening click conversion while
star-count changes repaint the stored fraction; the allow-zero checkbox changes
the saved service configuration, without changing the opening preview conversion.
This includes the one-star boundary: the preview keeps its opening nonzero scale,
while the saved one-star configuration separately normalizes to allow zero.
Numerical samples now share one whole-widget hit area, including fraction text
and blank space, with held-left drag input. The opening fraction-side conversion
is retained, matching Qt; dragging outside preserves the last valid value, while
an outside press clears it. These pointer routes have a separate actual Qt replay.
This implements the local example-panel leaf; broader service management and
rating sizing/preferences remain partial.


The browser viewer eye-menu collapse preferences now control the native menu's
real window/hovers/rendering sections, with all eight combinations recorded from
the actual reference menu. Native rows cover window top/frame state and initial
window defaults, passive backgrounds, pop-in focus/enable controls and viewer
checkerboard/greenscreen rendering. The reference's ICC toggle, duplicate-filter
checkerboard and pinned duplicates hover entry are not exposed in this browser
menu. The Linux always-on-top warning label is also absent. Native OS frame/top
requests use Slint's platform window properties; platform support can differ.
The three topology controls are validated within this browser-viewer scope
at `a7ca8166f`; broader hover/button/view-options families remain Partial. No deeper missing
action is presented as a placeholder. Options edits preserve concurrently changed
new-viewer defaults, and stale viewer/Options callbacks cannot save changes.

Eye-menu field toggles read and update their setting inside the same writer
transaction, preserving concurrently changed sibling preferences. Mixed root
separators precede their destination section, matching all eight Qt combinations.
Slint's materialized native context-menu tree is internal: authored regressions
check actual declaration order against recorded roots plus compiled menu data
and real action consumers; they do not claim direct OS-menu introspection.

The validated follow-up covers only those three collapse preferences. It adds
actual reopened checkbox and open-menu evidence while preserving the existing
eight-combination, transaction, ordering and consumer assertions. The actual
Qt rerun is unchanged. Its menu trees are recorded by intercepting `PopupMenu`;
only the Options pane has a Qt image. Native popup images therefore cannot
establish Qt popup pixel parity. Full Linux and fresh independent native review
passed at `a7ca8166f`. Evidence (checkpoint `a7ca8166f`, in git history before 2026-10-08).
Expanded native submenus overlap their parent at the right edge; their contents
remain readable, but the stills do not establish simultaneous parent
highlighting or universal popup placement.

The existing absent actions, Linux label and physical window-
manager limits remain; no broader menu or action completion is claimed.


Notebook alignment, gated tab hiding and middle elision have native consumers;
the broader GUI Pages/navigation/tab families remain partial. The dependency
hierarchy selector uses a fixed 190-pixel column of indented page rows. Its basic
collapse and keyboard behavior, right-click menu and row drag and drop are
described below; broader navigation remains unported. Tab thickness is 28 pixels;
native font metrics and equal overflow budgets differ from Qt's tab allocation,
so the exact retained substring at a given pixel width can differ. Middle fitting
preserves Unicode scalar boundaries, but does not yet preserve combining-grapheme
clusters. Labels and persisted page names are never replaced by fitted text.
Slint's software renderer does not implement item rotation. Vertical tab labels
therefore use SVG text resolved by Slint's own native font context and rasterized
with the appropriate quarter turn, preserving native font size, fitted labels,
selection weight and palette colour. Horizontal tabs retain native Text items.
Native hover text always supplies the cleaned full page name (joined lines,
maximum 256 characters); Qt may retain an empty or older tooltip when its stored
tab text did not change. Small native overflow arrows replace Qt's styled arrows.
Rust behavior/render tests for this slice are authored for hosted CI; locally only
real Qt recordings, formatting, diff checks and cached Slint source compilation
were executed.

Numerical rating examples retain a held Left button through an additional Right
press/release, with Qt's Left-priority press conversion. Delivered in-widget
movement continues after Right release; right-only dragging and released hover
remain inert. Slint 1.18 drops its private mouse grab on every button release,
so leaving the sample after the extra Right release cancels its capture: native
cannot resume that chord drag upon re-entry while Left remains held. Ordinary
single-button captured drags retain the previously recorded outside behavior.
This framework boundary remains explicit; full chord capture parity is not claimed.

The rating-preview evidence follow-up targets all four service-editor examples
for like, numerical and counter services, plus the inline counter input. The
earlier 640×900 export showed only the first example. New captures scroll the
actual owned editor at 640×1000. Full Linux run `37618131717` and fresh
independent rendered review passed for this one leaf.
Evidence (checkpoint `95bbbed2c`, in git history before 2026-10-08). Native examples retain the tested saved 20/15/12/12 icon sizes rather
than the Qt recorder's default sizing. Preview Window is an example label,
not evidence of a live Preview canvas. Captures retain the existing native
action sequence: the first like sample is selected and the first counter is 1;
the Qt final stills show that like sample cleared and the counter at 2.
These are different demonstrated states, not matched pixels. Broader rating
rendering and the cross-edge chord-drag limit remain outside this one-leaf scope.

The global missing-archive-time repair uses an owned native window for Qt's
warning, population-choice dialogs and job popup. Native scan/repair work runs
in the background and revalidates the captured candidates inside a single
content transaction. Cancellation before commit rolls back that transaction;
the reference can keep earlier completed batches. A completed background commit
cannot be undone by closing the window afterward. Existing timestamps, inbox,
unknown imports, the exact February 2022 tracking boundary, and legacy deletion
before import keep the recorded reference behavior (the last is counted but
cannot be filled). Reference repair writes do not refresh an already cached
media timestamp immediately; the recorder verifies the committed SQL and actual
media consumer after restarting. Native refresh reloads its timestamp consumer
on completion. Database file history is assessed separately below.

The native repair window keeps its wrapped explanations in a scroll viewport
above the action buttons, rather than reproducing Qt's separate dialog layouts.
Repair cancellation retains the pending worker result, so a commit that beats
the cancellation request still reports completion and refreshes media. Scan
cancellation remains immediate because it performs no writes. Deterministic
regressions hold the writer or withhold UI timer delivery to cover both orders;
the original reference fixture reproduces exactly on a fresh Qt replay.
Read-only test observation uses a container around each normal Slint button,
preserving the button's minimum/preferred size, stretch and focus behavior.
The narrow 440×480 question fits without scrolling. A shorter 440×360 viewport
tests actual overflow rather than requiring a scrollbar when none is needed.
Full Linux run `37682619326`, fresh reference replay and independent rendered review
passed for this one leaf. Menu, cancellation and ownership checks dispatch
callbacks; warning, population and completion buttons use measured pointer input.
The Qt recording proves questions and outcomes, not matching dialog pixels.
Evidence (checkpoint `2e2a24281`, in git history before 2026-10-08).


Suggested tags have real local-service most-used and recent consumers, per-service
Options list drafts and width/layout controls. The related panel searches (with
its weights, the three durations behind its quick, medium and thorough buttons,
and a search from the selected tags; see "The related panel" in the section on
tooltips, petition reasons and the related panel below), but file-lookup scripts
are still absent, so suggestion families and the default-notebook-page leaf
remain partial. All four reference
page choices are retained and saved; unavailable choices fall back to the first
available native page, as recorded with those Qt panels disabled. This does not
claim normal Qt Related/File Lookup availability. Opening captures existing
most-used panel availability, matching Qt; updates refresh an already-existing
panel without inventing a new tab. Native service-list editing uses owned child
windows instead of embedding the write input directly in Options.

The recent panel provides real history, add-only activation, the Clear
question and read-time decay (what is older than the newest few the option
keeps is forgotten for good), replayed from the reference. The suggestion lists'
own selection, keys, decorators and right-click menus follow the reference's
list boxes (`suggested-tag-list-interactions`); the related list keeps its
" (score)" after each tag, which the reference's does not show. A list's menu
has no "hide" or admin entries (the reference shows them only on media tag
lists and to repository janitors). No
recent/children/related/global
favourite-list aliases are promoted. Native most-used updates poll persisted
settings every 200 ms instead of Qt's publication subscription. New local
consumers preserve staged tag cancellation and retire their callbacks/timers.

The native notebook tree implements single selection, disclosure, collapse/expand
all and basic Qt cursor/activation keys. Its cursor and expansion state belong to
the live page owner and survive hierarchy edits; they are not a new persisted
session payload. It currently follows the reference's default of retaining child
expansion when a parent collapses. Its right-click menu and row drag and drop
follow the reference (GUI.md), with these differences: after a drop the tree's
keyboard cursor goes to the page shown, where Qt's resets its model and restores
the row it had saved (`tab_strip_interactions.json` records Qt's cursor landing
on the drop target or a neighbour); the drop indicator is a plain line or box;
the drag shows no pixmap, as a Qt drag does; and a drag held near the tree's top
or bottom edge does not scroll it, as Qt's auto-scroll does. Filters, depth controls, tree
history, cog options, empty-space page creation and optional
collapse-all-descendants behavior remain unported. The native sidebar uses a fixed
190px width, text toolbar buttons and 26px rows rather than Qt's splitter and
configurable tree geometry. Broader navigation/tree families remain Partial;
this slice changes only the original experimental show-tree option proposal.

File history is partial. The native frame has real local-domain and typed tag/
system-predicate query consumers, four sampled series, visibility, count/date
range controls, refit, refresh and asynchronous cancellation/owner guards. It
uses a local-domain dropdown, predicate list and typed input; the reference's
full shared read autocomplete results/favourites/children, tag-service/current/
pending controls, source editor, OR/system children, predicate context menus and
synchronisation controls are not yet embedded here. Its SVG chart compresses
flat runs for painting, shows endpoint dates/counts and uses ISO date text
editors; Qt's 25 rotated date ticks, full count grid/legend, native date picker
and persisted frame geometry remain different. Reversed ranges show a native
validation error and preserve the prior range. The store retains the recorded
sample boundaries (including omitted terminal events and repeated reverse event
timestamps). No completion is claimed for the broad file-history leaf or its
Database parent. Only simple single current local domains are accepted; complex
locations show the reference's simpler-domain message. Query cancellation keeps
the previous chart data internally and hides it until a successful refresh;
retired work cannot publish into a successor frame.

Native history uses one owned worker, a bounded wakeup channel and one replaceable
pending request/result rather than scheduling another thread for every refresh.
Superseded work is cancelled and only the latest live request can publish. The
current search executor still finishes an in-flight query before checking the
cancellation flag; closing drops results and the worker exits afterward without
blocking the UI. Thread startup is fallible and displays a retryable error.

Duplicate-filter background A/B intensity controls and the independent
transparency policy now reach the native duplicate canvas. Saved reference
zero is retained until Options Apply normalises the displayed value; None is
preserved. The adjustment follows QColor's 16-bit HSV rounding, including
black's initial lightness and saturation reduction on overflow. The normal
base is canvas white or the saved active override background. Arbitrary QSS
stylesheet palettes and the QColorDialog topology remain Partial, as
do other duplicate-filter presentation/actions. This slice does not claim
those parent rows. Actual Qt recording ran on 2026-10-05; Rust regression
source was authored but awaits hosted CI (no local Cargo execution).
The tab-wheel option now consumes real wheel input in native notebook bars.
Scroll increments use native 120px steps instead of Qt's scroll-button/tab geometry;
selection and scroll directions agree with the recording. Owned in-window tab
gestures now consume the independent normal/Shift chase and hover-navigation
settings and the disable-page-tab-drag flag. The persistent capture surface
survives nested-row changes, and rejects stale source parents, invalid targets
and moves into a page's descendants. Reordering/transfers preserve original page
keys and ordered media/selection rather than cloning pages.
Tab geometry publication includes the initial frame of rebuilt row items and
keeps key, parent and index together with the measured rectangle. The existing
real-pointer fixture replay also checks live row geometry and pressed identity
after repeated reorders; hosted CI validation remains required.

This consumer does not implement an OS QDrag loop, drag pixmaps/cursors, crossing
windows, media/external-file drags, or dropping into an empty
notebook's content body. Hovering a file drag over a tab to switch to it
(`interaction-tab-drag`'s second half) needs the pointer's place during an
external drag, which winit 0.30 does not report (its `HoveredFile` has no
position), and thumbnails cannot be dragged at all yet; the owner deferred it
(DECISIONS.md, 2026-10-27), and the leaf is out of scope for now.
A double-click on a tab or a tab row's empty space is Slint's own (the same
button and place within the platform's interval) and acts when the second
click is let go, where Qt's acts on the second press. Consequently the two hover-navigation preference leaves
remain Partial: their page-tab consumer works, but Qt also consumes them for
media/external drags. The broader navigation/drag/drop families remain Partial.
The Qt recorder supplies the source TabBar on synthetic drop events and
intercepts only QDrag.exec_ to observe whether a native source drag is offered;
it does not replace reference decision handlers or claim platform drag behavior.
Native pointer/Shift/Cancel/media/reopen replays and the saved transfer PNG are
authored for hosted CI; no local Cargo builds or tests were run.
The native router rejects captured pointer releases outside the live bar viewport,
including clipped tab rectangles and its reserved arrow area. The Qt overflow
probe records that raw `QTabBar.tabAt` can return a clipped tab index for an
off-viewport coordinate; this is a lookup probe, not proof of OS drop dispatch
there. Native viewport rejection is an explicit capture boundary, with platform
drop routing still outside the claim. Real Slint Move-event replays also retain
the press across `pointer-event(Move)` followed by `moved`, and preserve ordinary
unpressed tooltip hover.

Related-tag weights use native owned drafts and inline namespace/weight question panes rather than Qt modal child frames. The two tables share a native view selector while retaining independent selections and header sorts; Qt displays both lists together. Header order follows Python casefolding with full-row tie-breaking. Native Manage Tags now offers related suggestions for its captured service/files, local/all-known domains and storage/display graphs. Its single coalescing worker computes the full corpus cosine scores, applies the recorded two weight stages and integer truncations, then returns the first 100 base-score candidates. Qt additionally samples large search-tag populations under its quick/medium/thorough time budgets; native gives each search the button's budget (stopping at 85% of it, as the reference does) but does not sample, and has no alternate tag-context service, repository Manage Tags, or file-lookup scripts. These wider suggested-tab/default-page families remain Partial; importing duration values does not make their controls usable. Default-page fallback excludes unavailable panels and per-service notebook selection is retained within the owner. The recorded binary64 result-weight boundary (100 × 29% truncates to 28) and sibling alias/ideal deduplication are preserved. In display mode, all-known queries intentionally use raw co-occurrences with display totals, matching the reference’s different local/all-known behavior. Numerical floating-point edge behavior beyond the fresh small-corpus ranking fixture remains unverified.

The read autocomplete favourite/children panes now support selected batches and
favourite editing, with a stable pointer surface and actual SearchPage/OR
consumers. Existing favourite/child values are wrapped directly as typed tags;
new entry cleaning remains separate, including its removal of a leading
`system:` prefix. The children consumer intentionally cleans lookup spelling,
as Qt's `GetDescendantsForTags` calls `GetTagId`: literal `system:inbox` supplies
the `inbox` parent chain without changing its active predicate. Actual Qt
`read_tag_tabs.json` covers that boundary, wildcard parents, child removal and
restored negative tags; native/model replay assertions are authored but were
not executed locally. No broader parity count changes. Settings notifications
use one owner-held 100ms revision watcher for visible main read panes and detached
write editors rather than Qt pubsub. Favourite-menu commits advance that revision
just as accepted Options do; plain database writes do not publish an accepted-settings
notification. Count
queries remain synchronous, tab selection uses the native picker, and this
slice does not add the full inherited read-list copy/open/relationship,
decoration/display-mode, drag, or asynchronous child-query menus. Basic OR
children share selection/broadcast but retain their existing context-menu
boundary. Manage Tags' independently owned suggestion/related workers are
unchanged. Broader shared read/write autocomplete parents remain Partial.
The three thumbnail-navigation preferences have real staged/imported/persisted
controls and existing keyboard/wheel consumers. The independently assessed
preview-focus controls receive no additional credit in this batch; the broader
thumbnail family remains Partial. Default selection behavior and its range/ghost invariants use
the existing API; the optional last-hit origin is a separate live path.

The native regular grid implements vertical reveal and wheel scrolling. It uses
Winit's 60px normalization for one line tick and Qt's recorded default of three
wheel lines, with a page cap. Smooth physical-pixel deltas use that same scale;
platform-specific wheel-line settings, Qt's fractional wheel accumulator,
horizontal scrolling and wheel input directly over the native scrollbar remain
outside this slice. Non-finite/out-of-signed-int-range rates retain the previous
step without reproducing Qt's conversion exception; raw accepted rate text stays
saved. Malformed floating-point text silently preserves the previous setting,
including Unicode decimal digits and correctly placed underscores.

The real Qt recorder disables MPV availability only in its private offscreen
process, avoiding a fatal GPU-log callback that blocks initialization. Thumbnail
selection, scroll, Options and rate decision handlers remain unchanged; preview
playback is not recorded. Native real pointer/key/wheel replays and the
`thumbnail-navigation.png` capture are authored for hosted CI. The current
follow-up repairs overlapping narrow sidebar captions without changing the
navigation algorithms or reducing the original assertions. Adaptive paired-button
stacking is native accommodation: the Qt source has horizontal pairs, and the
wider reference image does not establish matching narrow geometry.
The visible search-content minimum now preserves intrinsic height so the existing
ScrollView has a real scroll extent; hidden search content remains zero minimum.
Actual wheel movement and strict viewport containment passed the repaired-source
full Linux regression and fresh four-frame review.
Actual saved Options captures and supported narrow/wider frame checks passed full Linux run
`37644009033` and fresh independent review. No local Cargo builds/tests or
mutation runs were performed. Exactly three navigation preference leaves receive
credit; sidebar, preview-focus siblings and broader parents remain separately
assessed. Evidence (checkpoint `1a49a30f0`, in git history before 2026-10-08).

The namespace-colour Add/Delete and OR-row namespace preferences now have staged
Options controls and real list consumers. Rejected namespace input closes its
Enter Text child and opens an owned Warning notice with the exact Qt message and
an OK acknowledgement. Parent Apply stays blocked until acknowledgement; parent
Cancel closes and retires either child. If a native child cannot open, a dedicated
namespace-list message displays the failure, retaining any rejected-input warning.
The broader namespace-colour editor stays Partial: colour-picker editing,
inherited list menus, and keyboard navigation are not added here. Native active
OR predicates retain their existing single-line layout and use the configured
OR header colour for that row; Qt decorates an OR header plus independently
coloured child rows. Qt's "OR connecting string (on one line)" currently has no
active renderer consumer; this slice does not change that inactive preference.
Authored native replays and namespace-colours-draft.png await hosted CI; no local
Cargo builds, tests or mutation runs were performed.
The namespace colour controls now replay Add sorting during active Shift and Ctrl+Shift ranges, along with enabled, no-op Delete clicks for protected and empty selections. These finite controls do not complete the broader namespace colour editor, colour picker, inherited menus, or keyboard navigation.

Ordinary remembered-window offscreen rescue now consumes the three GUI preferences
at the main and existing named-dialog placement boundary. Native monitor bounds
come from the opening Winit window; the check has owner-local state and preserves
hidden/retired-window boundaries. Winit has no portable available-work-area origin,
so the final fallback uses primary monitor geometry rather than Qt's taskbar/dock
work-area origin. Mixed-DPI global coordinate conventions and compositor-enforced
positions can also differ. Windows opened by `regular_dialog` are now fitted once shown, default
places included (see Frame locations); the named frames' default
parent/mouse positions, the
self-sizing media-viewer exception and dynamic Qt rescue after later screen/layout
changes remain unported. These limits keep the rescue controls Partial proposals;
exposing them does not complete the broader GUI/frame family. Deterministic
multi-monitor reference cases supply only QApplication screen geometry; the actual
GetSafePosition decision handler is unchanged. Native OS movement and authored
Rust regressions remain pending hosted validation.

Options > open externally now edits registered URL and MIME-specific file-call
queues with owned choosers and a staged nested calls child. Parent page/search
navigation and child launch paths exclude the owned shortcut editor while a
routing child is open, and vice versa. Blocked two-way list selection restores
the editor's current page. The eight finite
Add/Edit/Delete/choose/order controls have executable Qt recordings and authored
native/model persistence/consumer regressions; broader page/list parents remain
Partial. The first/default route reaches main thumbnail and live viewer buttons,
shortcuts and existing default menu actions; missing configured identities produce
owned Information notices, while empty routes use the OS launcher. Specific empty
filetype rows suppress inherited custom routes. Names wash only on parent Apply,
with stable-key deduplication and no same-name remapping of deleted definitions.

The current URL Add/Edit follow-up keeps its physical-button claim limited to
an unscrolled 960×800 scale-1 native view. Chooser answers remain callback-driven;
Qt's existing PNG depicts a later queue state and is not a paired chooser or
notice image. Full Linux run `37599290504` and independent review of six fresh
URL defining states passed, retaining full-state ownership/persistence assertions.
Other routing controls, broader parents and deferred platforms earn no credit
from this follow-up.

The nested File queue follow-up uses callback entry and answers. Its recorded
queue states contain names and callable keys, but no selection flags; selection
expectations come from recorder actions and queue behavior. Displayed names do
not establish native keys: complete saved Routing and Manager comparisons and
the post-Apply consumer provide that evidence. Six fresh native captures
use explicit queue/chooser/notice sizes; the historical Qt outer-panel image is
not a matching nested child image. Full Linux run `37605060836` and fresh independent
rendered review passed for exactly three nested File controls.
Evidence (checkpoint `1e2b2e25f`, in git history before 2026-10-08).
Outer MIME mapping controls, physical nested button coordinates,
universal geometry and deferred platforms receive no completion credit.

The outer MIME mapping Delete prompt now follows Qt simple-delete wording,
“Remove all selected?”, including when only PNG is selected. The nested File
queue still uses its recorded count-based prompt. The bounded outer Add/Edit/
Delete follow-up uses callbacks and explicit capture sizes; historical Qt
images do not show matching chooser, blank-child or confirmation states.
Full Linux run `37613614274` and fresh independent rendered review passed for
exactly MIME mapping Add/Edit/Delete.
Evidence (checkpoint `a6d28f4e4`, in git history before 2026-10-08).
No all-MIME exhaustion, universal geometry, inherited keyboard/column behavior,
broader ownership, parent or deferred-platform completion is claimed.

Run `37609745626` failed the MIME replay's ambiguous GIF setup and an existing
re-shown Options wheel assertion. The test repairs select the intended recorded
MIME code and replace cached geometry readiness with fresh callbacks through a
small resize. The precise cause of the missed wheel remains unproven; the
revised readiness test does not establish unresized hide/show reliability.
All prior behavior assertions remain; repaired full Linux run `37613614274` passed.
The failed source and diagnostic evidence remain separate and earn no credit.

OS calls are regenerated only in the opened routing draft, then persisted on
Apply, preserving registered-call-only transactions. Native regeneration assigns
the correct single-file pipeline; the reference manager's missing-file-OS branch
incorrectly assigns its generated file call the URL pipeline. Native choice
windows use an owned scrollable button list; Qt dialog decorations, MIME column
sorting/persistence, full inherited queue keyboard controls, deeper per-call
menus and legacy executable-manager/routing import remain unported. Registered
process launches run off the GUI thread and discard output, as the existing
bounded executor does; asynchronous spawn/runtime failures show a visible owned
notice if the owner survives. Viewer pause follows successful submission rather
than waiting for a bounded external process to finish. Closing an owner suppresses
late notices without closing an already submitted external program. Native
regression sources and PNG render assertions await hosted CI; no local Cargo,
Rust test or mutation execution is claimed.

The registered external-call Options list now implements ordinary deletion,
warning-aware duplication and both Add Defaults menu routes against executed Qt
list-panel callbacks. Typed callable/process drafts and supported reference
clipboard/JSON/PNG exchange are available, with independently owned children and
parent Apply/Cancel. The broader list/reopen remains Partial: legacy executable
manager settings are not migrated, opening only the registered-call page does not regenerate missing
Default OS launch calls, and reference column-state persistence is absent.
Supported column sorting itself uses the reference casefolded full-tuple tie
break and writes the sorted Options draft.

The separate Add Defaults proof uses the actual native menu only at an
unscrolled 1100×800 scale-1 view. Selector rows highlight selection rather than
using Qt checkboxes; question answers and selector toggles remain callback-driven.
The historical Qt callable-child image is not an outer menu/selector pixel
comparison. Full Linux run `37599290504` and independent review of six fresh
Add Defaults frames passed, retaining the full-state regressions.
Evidence (checkpoint `791b72d19`, in git history before 2026-10-08).

The validated two-leaf checkpoint covers only the registered-call Delete and
Duplicate actions. The actual Qt replay reproduces the selected questions,
ordered duplicate prefix/selection outcomes, key checks and reopened names;
random generated identities prevent whole-JSON byte equality. The reference
scripts question answers and its image depicts a callable child, so it supplies
no outer-list/question pixel or placement comparison. Exact-source full Linux
validation and independent review of all seven fresh defining frames passed.
Add Defaults, broader parents, launching and deferred platforms remain separate.
Evidence (checkpoint `1943b19d9`, in git history before 2026-10-08).
The first run also exposes a test synchronization error: after a declined warning,
the owned question closes immediately while the existing 30 ms timer refreshes
the button-disable flag. A bounded real-render wait preserves the original
non-modal assertion. A strict clone-assignment lint is repaired without a waiver.
The failed run and five available frames are diagnostics, not sign-off.

External-call Add/Edit, import/export and nested process/command controls remain
Partial. Recognized unsupported string-converter steps are preserved in native
registered definitions but rejected by reference export encoding; mixed valid
and wrong-class imports are rejected atomically instead of accepting the valid
prefix. An import asks the reference's "seems to be a bit weird" question for
each unusual call as it is added; a no stops there with the reference's "User
declined to add--the import looked weird.", shown on the list rather than in a
"Problem importing!" dialog.
Per-call PNG batches, drop import, input-rule clipboard controls and timeout
minutes controls are not implemented. The callable editor's test input rows
are the rule rows (one per parameter the job offers, those in use enabled).
'test call!' on an OS launch call opens its input at once, without the
reference's brief "Testing…". Testing turns both test buttons off
while it runs (the reference turns off only the one clicked). A test call's
results and errors are the reference's (`Looks good!`, its
`ExecutableException` and `BadReturnCodeException` texts with Python's list and
string quoting, and the first 256 characters of the program's output);
a timeout is reported in the reference's words too (W5-2; hydrus-rs stops the call at its timeout, not at the reference's 3-second check), cancellation says so in hydrus-rs's words. Cancellation owns/reaps
the direct child only; descendant process groups are not claimed. Ordinary
executable arguments use the process API; batch/shell interpreters retain their
own quoting semantics.

The command-editor checkpoint `6b5ca5ab4` validates only parameter editing and
full-template Copy/Paste within the finite scope below. Actual Qt recording covers
queue/selection behavior and exact clipboard review text, but substitutes dialog
answers and clipboard transport; its panel PNG does not establish nested-dialog
pixel parity or notification placement. The test follow-up targets live Add/Edit,
Delete/Paste review, missing-text notice and timed Copy/Paste feedback captures,
plus retained callbacks against a replacement editor. Broader command/process
parents, executable picker/PATH/launch breadth, output presentation and Qt
PageUp/PageDown/type-ahead/scroll-to-current remain outside the pair. Full Linux
and fresh independent rendered review passed.
Evidence (checkpoint `6b5ca5ab4`, in git history before 2026-10-08).

The first follow-up run passed the command tests but failed an existing
hide/show wheel assertion. That test now waits for measured, stable geometry
and inactive animations without weakening its expected result. Diagnostic images
also showed disabled-looking selected controls and missing CJK glyphs; readiness
assertions/settling and hosted CJK fonts resolve those captured presentation
issues in the successful rerun. All original wheel and command assertions
pass. The earlier evidence did not establish a persistent product failure.
Viewer drag anchoring uses the existing winit window's cursor-position API.
Physical cursor warping depends on the platform/window manager, as Qt's cursor
warping does. Headless native replays assert actual pointer-to-media movement,
live Options updates, Cancel/reopen and stale-owner rejection; the model replay
asserts exact Qt warp requests and the strict 50/51-pixel boundary. They do not
prove that an OS compositor permits the physical warp. Actual Qt was executed
on 2026-10-05 at 01:54:44–46 UTC with synthetic pointer coordinates and captured
warp requests; no local Rust build, test or mutation run was performed. Broader
touch input and the other mouse controls remain independently scoped.

The ordinary browser viewer's hover-tag wheel policy is covered by actual Qt
`viewer_tag_wheel.json`, recorded on 2026-10-05 at 02:14:41–43 UTC. It includes
all four persisted choices, child-scroll consumption, short/long-list edges,
strict delay boundaries, direction changes, media grace and retained/clamped
positions. The unusual Qt direction-reset threshold of 250 seconds is retained.
Native list rows use measured native font height; a Winit line tick scrolls three
rows. Platform wheel-line preferences, Qt's fractional wheel accumulator, full
tag-list selection/context actions and hover panes absent from preview/filter
canvases remain outside this control slice. A real native wheel/navigation/zoom
replay and `viewer-tags-wheel.png` capture are authored for hosted CI; they were
not executed locally. No new broader hover/list/preview claim is proposed.

GUI formatting settings are owned values rather than mutable formatter globals.
ISO and byte precision reach the existing GUI display consumers documented in
`gui-format.json`, with staged Apply/Cancel and reopening preserved. ISO uses
Python's current local offset rather than historical target-date DST; separate
UTC/New York/Berlin recordings cover the distinction and POSIX year-one output.
Time-picker and duplicate-review relative suffixes intentionally retain the
reference force-no-ISO behavior. Existing refresh paths update cached labels;
immediate whole-application broadcast timing is not claimed. Backend-generated
network waits now use the engine’s owned saved formatting; settings reload
wakes existing bandwidth/gallery jobs to refresh their labels while preserving
usage, tokens, deadlines, progress and cancellation. File import size limits,
critical-drive diagnostics and network whole/range over-length errors read
saved byte precision. The real reference backend recording holds time and
supplies scripted wait, response and free-space inputs without modifying its
business handlers. Native regressions cover actual asynchronous waits, loopback
HTTP, file rejection and persisted critical-drive pauses; hosted execution is
pending. These consumers share the core ISO formatter without depending on GUI
models or mutable formatter globals.
Integer-locale, radio Return force and menu-button wheel are outside this slice.

Drag and hover-wheel input now use each viewer's own active/closed lifetime,
rather than the main window's latest-viewer slot. Several visible viewers keep
independent drag/wheel state and read saved preferences on every input, as Qt
does. Applying Options therefore reaches earlier visible viewers; drafts and
Cancel do not. Closing an earlier viewer retires only its own handlers, leaves
the successor active, and retained/re-shown closed handles cannot act. The
focused two-owner native replay is authored for hosted CI, not locally executed.
The sibling connector fade and custom-namespace preferences now have typed import/persistence, staged Options controls and segmented painting in every existing native sibling-annotation consumer. As in Qt, storage-list terms do not permit fades, while write-autocomplete predicate terms do. The broader Tag Presentation and tag-list families remain Partial: this slice does not add sibling decorations to native surfaces that never had them, expand OR rows, or complete list menus/navigation. Native fonts, palettes and clipping follow the existing Slint lists; the reference and hosted native PNGs expose the rendered solid/gradient states. Solid backgrounds start at each run’s left edge; Slint’s default child centering would otherwise extend a later solid run over the connector gradient. The selected PNG is saved before its unchanged gradient assertion so a hosted failure retains paint evidence.

Sibling colour replays also capture a selected collapsed-parent suffix with a different namespace colour. Qt and native extent checks keep its gradient fixed while the viewport grows and preserve the earlier solid ideal colour in the trailing area; native font/padding differences remain bounded.


Options > maintenance and processing now exposes the three independent browsing,
mouse and Client API idle timeouts as minute controls (1–1000) with the reference
ignore choices. The three thresholds reach the running idle-only session
autosave monitor on its next check, with the strict two-minute boot guard and
strict activity boundaries. The mouse timeout counts movement anywhere on the
desktop where the desktop can say (see "Idle from input outside hydrus-rs's
windows", above), and only over its own windows elsewhere. This does not implement
high-CPU maintenance scheduling, CPU-busy detection or the broader idle settings.
Ignored controls reopen with a hidden one-minute value, matching the recorded
Qt constructor/multiplier behavior. Unchanged Apply normalizes raw imported
seconds to the displayed floor/bounds (0/59/119 to 60; 60060 to 60000). Cancel
keeps raw seconds. Explicit edits merge independently; implicit normalization
does not overwrite a newer value saved while the dialog was open. Native timing/persistence/Cancel/PNG tests are
authored for hosted CI; only the actual Qt recorder and source checks ran locally.

The external-command argument and template-clipboard controls are replayed against
`external_command.json`: actual Qt CRUD/reordering and current-row/Shift behavior,
list keyboard copy/delete, six reverse-selection/current/anchor edge histories,
exact parameter text prompts, and ten split-space
paste inputs accepted or declined. The native command draft keeps raw pasted rows
until acceptance while its example/copy and saved arguments use the reference
cleaning. Clipboard access errors are explicitly owned and do not alter the draft.
Qt's platform-specific list PageUp/PageDown, type-ahead/scroll-to-current details,
physical tooltip placement, executable picker/PATH and complete command-dialog
geometry remain outside these two control leaves; the broad command parent stays
Partial. Native real key/owner/store regressions and the command PNG are authored
for hosted CI, without local Rust execution or mutation testing.



## Metadata filesystem workers

Manage Times and Force Filetype now dispatch finite, GUI-owned asynchronous
work on captured targets. The actual Qt recording in
`oracle/fixtures/metadata_file_jobs.json` covers nine worker inputs plus two
rejected dialogs, real temporary files, strict delayed timestamp popup
publication, file/64-file cancellation boundaries, normal finish/dismiss and
copy-fallback cleanup scheduling. Authored native regressions retain actual
DB/filesystem consumers while waiting for asynchronous completion, and protect
retired parent/date-child callbacks, successor slots and changed selections.
The store replay compares recorded durable prefixes and popup publication,
uses real persisted popup cancellation, preserves timestamp DB updates after
disk cancellation, and checks cleanup queue eligibility at +3600/+3601.

`audit-media-times-disk` and `audit-media-force-rename` remain Partial, with
zero completion promotions. Windows locked files, hardlink/same-file
destinations, cross-device/read-only overwrite, metadata/permission recovery,
full prefix-lock/concurrent storage-relocation behavior and reference exception
presentation need further evidence. Native per-hash media claims and copy-only
shared imports protect existing ownership rules. Copy fallback uses the existing
DeleteNeighbourDupes backend, but the new tests do not execute its maintenance
runner or prove unavailable-file retries. Native errors finish the active job
and publish an error popup; fallible worker-spawn errors currently reach the
caller/log. Broad metadata and generic job/shutdown lifecycle families remain
Partial. Rust regressions are authored for hosted CI and were not run locally.

Importing work slots use runner-owned RAII counters rather than mutable global
controller counters. All five exact controls have typed legacy migration and
live queue consumers, including independent watcher check/file loops. Native
pending jobs re-read saved settings and owner/paused state within one second;
page closure cancels its network job within 250 ms, retaining the permit through
ordinary cleanup. A current blocking local import may finish before releasing
its slot. Invalid saved capacities have effective runtime bounds of 1–500;
raw integer storage is preserved until an Options Apply normalizes the controls.
Per-kind limits and queued-job admission are separate from network semaphores
and subscription concurrency. The broader importing/page families remain
Partial, and no parent is proposed complete. Actual Qt options/controller
boundary recording and screenshot inspection ran locally; the authored
model/native/live-downloader regressions await hosted CI. No local Cargo build,
Rust test or mutation run was performed for this slice.
Monotonic persisted queue identities prevent retired workers from adopting a
successor after SQLite reuses a deleted maximum row. Store opening persists any
pre-upgrade maximum before a runner can own/delete it; initialized stores retain
their saved high-water mark without rewriting it on every reopen. Late seed
updates also qualify the seed by its queue. Pending-pause, deleted-owner replacement and
retained Options callbacks after reopening are covered by authored regressions.
FIFO fairness and background repeater scheduling cadence remain outside this
five-control slice.

The two global viewing-statistics cleanup actions now use owned confirmation and
completion notices. Culling preserves the reference's minimum-before-maximum
order, separate media/preview rules, zero/None limits and invalid-bound errors.
Native SQL writes are atomic and reject time bounds outside its integer range;
errors are shown in the owned warning notice instead of a global Python traceback.
The preview rules also feed the owned timed still/poster display consumer described
above; cleanup remains a separate action rather than the source of timed views.
Broader database maintenance and viewing-statistics families remain Partial.
Actual Qt handlers and the reference SQLite module were recorded on eight cases;
native/model regressions and a question PNG are authored for hosted CI. No local
Cargo build, Rust test or mutation run was performed.

The per-service already-exists filter action uses an owned detached shared tag
filter editor, while Qt opens its modal editor from the cog menu. Accepting
enables the test and stages the captured service's filter; Cancel and owner
retirement do not save it. The importer already stored and consumed this filter,
and now has a native editing route. Actual Qt recording covers real modal
Cancel/accept, saved typed-object reopening, and real per-service mapping reads
for parsed/additional tags, including disabled-test bypass. Authored model,
native and real local-file-importer regressions await hosted CI; no local Cargo
build, Rust test or mutation run was performed. This closes only the original
`import-existing-tags-filter` action; broader service/import-option parents
remain Partial, including other unimplemented controls.

The four original Files and Trash removal controls now have staged typed settings,
legacy migration and live archive/delete-filter, thumbnail/viewer deletion and
thumbnail strict/merge move consumers. Removal is a page effect independent of
physical storage changes. Default false retains trashed rows; enabled trash removal
intersects actual current trash membership and excludes the one-domain trash view.
Filter removal includes keep/delete decisions, optionally skips, and returns focus
to the surviving skipped file. Page identity is captured before asynchronous user
answers, so switching or closing a page cannot redirect a removal to its successor.
Hidden/retired filters and retired viewers reject removal callbacks. Existing
physical migration semantics are unchanged. General out-of-process/API content
updates are not yet broadcast to all native open pages; these proposals cover the
reachable owned native actions, and the broader Files and Trash parent remains
Partial. Actual Qt recordings execute filter close and MediaList pruning; authored
model/store/native regressions await hosted CI, with no local Cargo/Rust/mutation
execution.

Local transfer confirmation parity is limited to the two Files and Trash
checkboxes and thumbnail local-domain add/strict/merge commands with explicit
sources. The broader locations and Files and Trash parents remain Partial:
remote locations, viewer locations, shortcut source selection and importer
transfers are outside this slice. The four removal-from-view preferences are
covered in a separate finite Options slice. Native transfers use one
transaction and revalidate live memberships/service keys after confirmation;
the reference schedules a block worker using captured media. An unavailable
source is skipped, a replaced service is rejected, and a strict destination that
became current is left alone. Large transfer jobs currently execute synchronously
on the GUI thread, without the reference's progress/cancellation worker.

The copy question preserves the reference's count before its final local filter:
a selected trash-only file can contribute to the question while never reaching
the migration. Merge preserves an already-current destination's time; restored
destination memberships keep their recorded original import time. The evidence
packet proposes only the two original Missing Options leaves. Authored Rust and
native regressions await hosted CI; no local Cargo build, Rust test or mutation
run was performed for this slice.

Tag and rating shortcuts: only local tag services take tags (no pending or
petitioning to repositories); the tag is typed rather than chosen with an
autocomplete, and the rating typed rather than clicked on a rating control.
They run in the media viewer only (not on thumbnails), from the "media" and
"media_viewer" sets and the custom sets turned on in the viewer. The
interactive "popup ... entry dialog" commands and file domain commands
aren't offered.

Options > shortcuts' set lists: the command editor still offers only the
commands with a native executor (three for the main window, six for the
viewers), so editing a default binding for another command replaces it with
one of those, and only those run. Default bindings with data are shown, not
run. The viewer's "edit shortcuts" opens the whole options dialog rather
than a shortcuts dialog of its own. A custom set can't take a built-in set's name (the reference only
keeps custom names apart from each other). "restore defaults" chooses from
buttons rather than a list, and the help shows in a message window.

Options > shortcuts' custom-set add/edit/delete, "restore defaults" and the
command editor's mouse capture (press/release, double-click, vertical wheel,
every button) are replayed against the reference's recordings in
`tests/gui/options_shortcut_sets.rs`. "delete" with no custom set selected
does nothing here, where the reference still asks "Remove all selected?".
Three options the client keeps but does not consume (the Qt locale for
integers, the media viewer rescue padding, the toaster's other-display freeze)
are real, staged controls whose values round-trip (`tests/gui/options_gui_kept.rs`); nothing native reads them yet.

Shortcut capture now has an owned Options > set > command path and persisted
keyboard consumers in the main GUI and media viewer. The two capture policies
migrate from typed legacy booleans. Legacy shortcut sets remain retained as raw
legacy objects; this slice does not decode those bindings or implement the full
command catalogue, custom named sets, multi-selection or shortcut exchange.
Only the original keyboard capture leaf is proposed FirstPass, contingent on
hosted native/model/Store validation. Parent shortcut workflows remain Partial.

The mouse capture leaf remains Partial/0. The reference uses native Qt double
click events and vertical angleDelta; Winit supplies ordinary button events and
line/pixel wheel deltas. Capture uses a 400 ms/five-logical-pixel double-click
fallback, while the viewer uses five physical pixels. Lines map to 120 angle
units and pixel Y is borrowed directly. Multi-button masks, platform task-button
mapping, trackpad angle semantics, global cross-viewer wheel state and native
platform double-click thresholds are not established by the offscreen Qt
recording. Authored Rust tests await hosted CI; no local Cargo build, Rust test
or mutation run was performed.

Shortcut execution now uses permanent owner guards in addition to visibility:
viewer routes read their existing canvas tracker; the main route retires only
through the client’s accepted-exit hook. Exit confirmation, Cancel and its
auto-yes path remain owned by client_exit. Native regressions cover retained
close/show, independent successor dispatch and untouched F7/default command
Apply, with hosted execution pending. This adds no original leaf proposal.

Exit confirmation now checks the main binding's permanent activity and visibility
before asking, timing out or running its retained close continuation. Cancel
preserves the owner; accepted close remains terminal after re-show. Normal rebind
already drops its prior exit timer references; the added guard also protects a
retained timer or close continuation. Native regressions cover a retained timer,
full main-window rebind, hidden acceptance and accepted close/re-show. Hosted
execution remains pending; this adds no original leaf proposal.

The main menu's page-change callback slot now holds a weak reference to its
title callback: the title callback owns menu hooks which own that same slot.
Live window callbacks and the menu timer retain the title callback, while the
weak back-edge permits pages, rows and workers to retire with their owners.
The refresh callback also refers weakly to the duplicates sidebar, whose
file/viewer launch callbacks reach that same refresh callback. The window's
duplicates-action callback owns the sidebar while the window is live; an
ordinary search window installs these launchers too.
Native regressions assert release before thread exit and retain the existing
two-second Store-release deadline. Hosted execution is pending; no local Rust
build or test was run. This ownership repair adds no original leaf proposal.

The three original thumbnail-cache controls now govern the real owned native grid:
saved byte/unit and timeout preferences plus Help/debug clear. The reference can
compress stored bitmap bytes; native accounting measures its decoded RGB/RGBA
pixel buffers instead. Missing thumbnails use a bounded 128-byte negative entry.
The byte limit covers cache-owned buffers, not images still held by the renderer,
loader queues, or icon/tag metadata. A cache is shared across pages of one main
GUI incarnation; separate main windows own separate caches rather than sharing
the reference process-wide cache. Image, tile, prefetch and video cache controls,
other debug actions and their parents remain Partial. Reference soft insertion,
last-access expiry and immediate saved-policy maintenance are preserved. Native
regressions are authored for hosted CI; no local Cargo/Rust/mutation runs occurred.

Page sidebar/preview splitters and the four Pages > sidebar actions now have real
consumers. Drag tokens capture a page and a monotonic window incarnation, so a held
old press cannot resize a successor binding. Live sizes are associated with both
PageKey and SearchPage owner identity: closed/reopened live pages retain geometry,
while fresh session pages use global defaults. Session serialization/cache APIs
remain unchanged. Signed YAML positions and the separate ClientOptions exit-save
switch import into typed preferences; the historical positive-vpos calculation
uses horizontal total minus vpos, as recorded in the actual Qt probe.
The native still/poster layout reserves 80px for the other pane and uses six-pixel
handles with a scrollable sidebar; Qt's intrinsic minimum sizes and four-pixel
handles differ. Actual Qt SaveNow retains the hidden inner preview size, including
an unsaved resize, and saves hidden sidebar width zero. These boundaries reach the
native menu and accepted-exit consumer. Root integration must retain the newer
accepted-close incarnation guards and weak AfterChange callback ownership.

The editable hide-preview setting remains a scoped Partial action. Typed staging,
persistence and new/reset layouts are implemented, and successfully rendered
previews now retain independent accepted file identity, interval and bounded frame
snapshots per live PageKey/SearchPage incarnation. Actual Qt A→B→A, whole-window
hide/show and live close/unclose keep each accepted canvas and interval while the
global flag rejects SetMedia/clear. Native follows those successful-render boundaries;
normal hide with a visible splitter finishes and normal show restores a successor
interval. A previously collapsed splitter independently rejects clear/update,
including a page switch after the global flag is disabled. Its one shared
worker pool remains two workers plus one queued request, with logical retry for a
displaced or normally suspended unaccepted request. Normal return resets its pending
start; displacement under global hide retains the original request time. Rendering
snapshots have a 64MiB soft LRU bound plus the currently shown oversized frame;
evicted snapshots re-decode their accepted identity without counting another view.
A failed restoration remains blank until another page-show/request, rather than
repeating decode every refresh. Broader image-cache controls are still Partial.

The remaining hide-control boundary is explicit in `hidden_page_preview.json`:
actual Qt accepts current file/start before its first raster is ready. Native keeps
the previously reviewed successful-raster gate, so a cancelled or failed first decode
has no accepted file/view, and normal hide before that decode finishes has no view to
save. Cache eviction may also require a loading/blank reconstruction frame instead
of Qt's resident per-page renderer. Existing failed/cancelled decode regressions stay
intact. Native membership/accepted-close retirement finishes successful trackers once,
even if a callback retains a stale SearchPage Rc; actual Qt CleanBeforeDestroy while
globally hidden can refuse its clear, as the recorded accepted cleanup probe shows.
Whole-window suspension without the global hide flag retains the native's existing
finish/clear policy. These renderer/lifetime differences prevent full completion
credit for the original hide control. Broader sidebar/search, preview playback,
hover/rating and structural Options parents remain Partial. No canonical inventory
status or overnight completed ledger is edited here.


The four thumbnail modifier-preview preferences now have typed legacy import,
staged native Options controls and live Ctrl/Shift click and Shift-key consumers.
Each duration-only child retains its value while disabled. The existing ghost
navigation preference is disabled when Shift preview focus applies to every
file, retaining its saved value. Eligibility uses the clicked media's duration:
a singleton `Some(0)` has duration, while Qt's zero-sum collection has none;
a collection's static preview representative does not bypass a timed member.
Plain clicks and anchorless Shift fallback still focus normally. Rejected modifier
targets retain the current preview, without reloading its pixels or restarting
viewing time. The existing owned preview decode/statistics implementation remains
the consumer; this adds no animation, fade, blurhash or renderer-family parity.
Actual Qt recordings cover all sixteen Boolean policies and 192 selection steps,
plus five private real-media duration shapes. Native rendering and Rust regressions
are authored for hosted execution; no local Cargo or Rust tests were run.

Open Externally routing and namespace colours now have distinct native Options
row kinds. Their former shared value rendered both unrelated editors on each
page. Existing native workflows assert the correct page family and keep their
routing and namespace render captures for hosted review. This integration repair
adds no original leaf proposal; runtime and rendered verification remain pending.

The two original Manage Tags default-sort Options controls now reach separate
search-selection and current-viewer-file consumers. Settings import legacy
presentation contexts 1 and 3 independently of sidebar/viewer tag-display sorts;
staged saves merge only the changed context. Native local service tabs capture
opening defaults, remember separate text/count orders, and preserve local sorts
across subsequent default changes. Sorts use sibling ideals when sibling
information is enabled, without replacing the logical stored tags or their
existing segmented colours. Broader Manage Tags transactions, repository tag
services, immediate viewer commits, and tag-sort parent families remain Partial;
this slice signs off only the two default-sort controls. Model, import and native
regressions passed full Linux validation at `7c74c6171`; no mutation runs occurred.

The validated four-leaf follow-up repairs the shared Options row allocation for
the two Manage Tags defaults and namespace-grouping Add/Edit. Native sort choices
remain vertically stacked, unlike Qt's horizontal controls. Actual geometry
regressions check dropdown separation, containment and the following heading at
normal and larger viewports; the page retains its natural scrolling. Reference
parent images show initial defaults while saved native captures show applied
values. Separate consumer captures have recorded behavior support but no matching
Qt consumer PNG. The actual Qt rerun is unchanged; full exact-source Linux and
fresh independent native review passed for exactly the four selected leaves.
Evidence (checkpoint `7c74c6171`, in git history before 2026-10-08).
At 900px, some namespace-grouping explanatory prose clips horizontally; the
selected captions, dropdowns and scrolled queue controls remain readable. The
internal queue viewport shows only part of the stored raw list at once; complete
raw-value equality is covered by passing assertions.

The four experimental download-page update preferences now reach owned native
gallery/watcher list status and sorting. This throttles presentation reads rather
than importer/network work. The reference formula samples displayed items before
refresh, uses `max(minimum_ms / 1000, items / denominator)`, falls back to one second
for a zero denominator, and updates only after the pending deadline has passed.
Reference JSON fixtures use round-trip float parsing: the default decimal parser
could shift a recorded deadline by one ULP. The deadline formula and exact replay
assertions are unchanged.
Saved changes affect the next period without resetting that deadline; explicit
refresh resets it to zero. The native uses the existing current-page identity,
a weak window and permanent binding retirement instead of Qt sidebar objects;
there is no added worker or asynchronous list completion. Highlighted jobs and
independent aggregate/close consumers still read live Store state. Render-time
reentrant page reads defer the list tick without consuming its deadline; a
pending explicit refresh uses weak page identity and cannot force a successor
page. Hosted timer/held-borrow regressions remain unexecuted locally. Four original
Missing controls are proposed conditionally on hosted native/model/Store execution
and render review. Other speed/memory, download pages and Options parents remain
Partial; no canonical status or parent credit changes. No local Cargo/Rust or
mutation tests were run.

The finite one-line OR connecting-string editor now stages and saves the raw
reference `or_connector` value (factory “ OR ”), including blank, whitespace,
Unicode and programmatically loaded newline content. New legacy imports convert
the value; previously imported stores read their retained ClientOptions until a
native override exists. The real Qt renderer's custom-connector loop is inside a
disabled triple-quoted block: its active predicate list keeps “OR:” and coloured
member rows, and ToString/copy/export still use literal “ OR ”. Native preserves
its current one-line OR labels, canonical predicates and separate namespace/OR
colours for every edited value; it does not activate the reference's dormant
renderer. The actual Qt recording covers save, Cancel, serialization/reopen,
labels, member/header colours and default/collapsed copy output. This signs off
only the original editor control; broader OR list layout and renderer families
remain Partial. The original author packet's pending validation is superseded by
the exact-source Linux checkpoint below.

The OR editor regression adds settled reopened ASCII/fox frames and physical
Select All/Copy with a clipboard sentinel at one supported 900×900 viewport.
The Linux system selects bitmap-only Noto Color Emoji, while Slint 1.18.1's
software renderer requests outlines. Startup now prepends bundled SIL-licensed
Noto Emoji outlines before the platform's preferred emoji face in the actual
sans-serif/system-UI text fallback chains, retaining their preceding fonts and
implicit system tails. An emoji-only mapping was insufficient because these
text chains reached the bitmap font first. Fontique repeats the retained prefix
in its implicit tail for unsupported characters; repeated setup does not grow it.
Explicitly requested bitmap fonts or configured bitmap primaries can still
outrank the fallback. Emoji are monochrome and need not match Qt's glyph shape
or colour. The adapter uses Slint's internal font context, so runtime,
build helper and core are pinned together at 1.18.1. A font-selection regression
checks the actual text-control chain's fox font, unchanged representative
Latin/CJK/symbol glyph choices and unchanged script fallback lists; the
real reopened field must paint ink before selection. The fresh Qt replay remains
byte-identical. Full Linux validation and independent fresh image review pass at
`88e9851e6`: all 2,198 workspace tests, including 714 GUI and 67 media tests.
The stronger font-selection test rejects the earlier Emoji-only adapter; its
failed full run and blank field remain diagnostic history. The local cached-library
probe is separate from current application validation. Exactly one original leaf
is published, bringing the ledger to 375 with no existing candidate pending;
there is no parent credit or custom OR renderer activation. Windows/macOS remain
deferred. Evidence (checkpoint `88e9851e6`, in git history before 2026-10-08).

Default and registered single-file launch dispatch now reads current Store
file-domain membership explicitly. The lightweight basic metadata reader leaves
locations unloaded; treating that empty field as authoritative had rejected every
local file before OS/process dispatch. The corrected boundary still rejects deleted
files with retained bytes and accepts restored membership after Store reopen.
Existing exact OS launch vectors and registered process deadlines are unchanged;
a focused native deletion/restoration/retirement regression is authored for hosted
CI. No local Cargo/Rust/mutation runs or additional completion credit are claimed.

Delayed file-view removal callbacks now retain a weak source-page handle instead
of keeping a replaced panel alive through its viewer. They still verify active
binding and open-page identity before removing rows, including externally retained
forgotten pages; they never redirect to the successor current page. Native replay
fixtures that assert trash pruning explicitly enable the saved removal policy,
whose reference default is false for both page and viewer lists. Exit cases start
a fresh binding after accepted close, and advanced deletion emits from a visible
main owner. Every existing assertion, count and deadline is preserved, with an
additional real pending-viewer/session-replacement regression authored. Hosted
execution remains pending; no local Rust/Cargo runs or new completion credit.

The finite Media Playback embedded-ICC switch now has typed saved/imported
state and actual decode consumers. Ignoring an embedded profile still follows
Qt's separate PNG gamma/chromaticity fallback. A saved policy change refreshes
accepted static rasters and sharp tiles without resetting zoom, focus or viewing
intervals; asynchronous replies carry their admission policy/generation. The
native owner watchers poll saved settings rather than using Qt's global cache
publication bus. Stored reference/native thumbnails are profile-free, so the
switch does not regenerate previously stored thumbnails or rewrite durable pixel
hashes. Future imports and explicit maintenance conversions use the live setting.
Native ugoira/WebP players preserve paused frames and use the current policy for
future conversions; this does not promise cancellation of prefetched animation
frames. The reference's static image-cache notifications do not subscribe its
animation widget either.

The recording covers deterministic embedded PNG/JPEG/WebP, PNG gamma and combined
embedded-plus-gamma fallbacks, ordinary PNG/JPEG/GIF, composed animated WebP frames
and profile-free thumbnail bytes. Existing format/plugin and mpv limitations
remain: this control does not establish universal image-format/renderer parity.
The browser eye menu's ICC action (since 2026-11-03) flips the same switch. Broader media rendering
and playback parents remain Partial. Native regression/render source is authored
for hosted validation; local checks used the actual Qt recorder, Python/source
invariants, direct rustfmt and diff inspection only.

“Allow loading of truncated images” is ported (see Truncated images, below).

The selected collapsed-sibling fade probe measures pixels inside the actual
painted tag-text rectangle. The outer selection strips use the palette blue and
also matched the old colour-only gradient classifier. Exact hosted 760px and
1100px snapshots both show the suffix gradient at x306–377; only the selection
strip moved with the viewport. The unchanged fade-extent equality and trailing
solid-colour assertions still verify rendering. Production paint is unchanged;
cached Slint/static checks are separate from pending hosted Rust execution.

The overflow-tab pointer replay waits for its actual strip and tab measurements
to match the current viewport and wheel offset before delivering input. Headless
paint pumps timers before layout; hit rectangles are published on a following
1ms timer, so one render does not guarantee current geometry. The bounded wait
keeps the exact full-name hover, target-key, clipped-target and captured-drag
assertions, and leaves production pointer routing and paint unchanged. Hosted
execution must validate this replay correction; no local Rust tests were run.


The original File > open > quick export directory action now has a native command
and an owned saved-directory consumer. It shares ExportSettings with the existing
Default export directory editor/manual export consumer; no second last-used path
or new preference is introduced. Configured missing paths are opened without a
validation dialog or creation. On non-Windows platforms, reference legacy
backslash recovery only applies when the original spelling does not exist.
The fallback is created only for an unset preference. Home lookup is owner-local:
POSIX HOME (including an explicit empty value)/account fallback and Windows
USERPROFILE/HOMEDRIVE+HOMEPATH follow
Python expanduser rules without changing process environment. The POSIX resolver
uses the standard-library home API with a local deprecation allowance; its
Windows ambiguity does not apply to that cfg-limited branch. An unavailable home
reports the reference text. Missing
home and creation/read errors use the existing popup queue; OS opener failure
handling remains the existing platform launch behavior. This menu action has no
Cancel dialog of its own; recorded Options Cancel preserves the saved consumer
path. Hidden/rebound/accepted-close owners and resolver-induced hiding reject the
launch and fallback creation. Broader File/database menu families remain Partial.
Rust/native render regressions are authored for hosted validation; local checks
used actual Qt, Python/source invariants, rustfmt and diff inspection only.

The native legacy **colours** controls and Help **darkmode** action affect the thirteen represented painted roles rather than switching the application style or OS theme, matching Qt's legacy override policy. Native RGB picking uses three bounded channels and a swatch with OK/Cancel; Qt QColorDialog additionally offers HSV/HTML, palette history and its platform picker. The structural coloursets family retains this topology boundary and earns no concrete-leaf credit. Generic controls keep the native application palette; Qt QSS support and whole-platform palette editing are separate unfinished style work. Synthetic preview status text remains native status UI, without claiming a Qt canvas text counterpart. Saved role propagation is owner-local and bounded to 250ms; no process-global mutable colour preferences are introduced.

The preview default-zoom control now reaches existing accepted still/poster geometry, including per-filetype preview scale rules, DPR and centered overflow clipping. It does not add interactive preview zoom/pan or player/embed controls. Qt chooses media before decoder completion; native geometry is sampled only after a successful accepted raster and retains the original request timestamp. Saving a choice alone preserves the current image, while actual pane resize reads the new default; unrelated Options and ICC/cache replacements do not reset it. Native resize follows the current preview default; the separate viewer zoom-lock controls still apply to full viewers. Actual Qt geometry/control evidence is recorded; native/model tests and exported PNG review remain pending hosted CI. Broader preview/media-playback families retain their existing Partial boundaries and earn no parent credit.

Thumbnail appearance: saved blurhash fallback and the editable/browsable
background path now reach real native loader and viewport consumers. Existing
imported stores recover their retained reference preferences if the new native
key is absent; an edited native value wins. Background decoding uses Slint's
image formats and the native file dialog, with a path-keyed owner cache matching
the recorded cache behavior. Both reference renderers inherit/use the fixed
viewport background; it is not conditional on the renderer preference.

Fade and the new-rendering-tech checkbox remain Partial, with zero completion
credit. The native page admits a creation-time paint policy and the full
decorated cell participates in its transition, but Slint's software renderer
multiplies primitive opacity rather than blending Qt's already-painted QPixmap.
The old-mode cumulative alpha is an effective-opacity approximation, including
its frame-count accumulation; repeated Qt integer pixel compositing is not
reproduced. Native virtual rows do not implement Qt's manual canvas pages or
QGraphicsScene layout/performance engine. The owned snapshots and lightweight
cache-admission identities do preserve decoded-image/selection transitions,
interruption, cache eviction/reset, cached scroll revisits and GUI retirement.

This slice proposes only the two concrete blurhash/background leaves for
FirstPass after exact hosted execution and native rendered inspection; it adds
no completion credit for fade, renderer tech, parents, aliases or cache breadth.
The new native tests/three native PNG artifacts are authored and unexecuted here;
no local Cargo/Rust tests/builds or canonical status writes were performed.

Combined colour/thumbnail regressions now cover saved palette replacement during
an actual row fade, discarding current/previous old brushes while retaining the
decoded cache and real physical-membership roles. The colour-count render fixture
explicitly disables fade and blanks the extracted paint images. Nonempty-background
exit Cancel/accept/re-show/fresh-binding coverage is authored; hosted execution
remains pending. This correction adds no completion credit or renderer fidelity.

The combined colour/thumbnail integration copies all eight saved local/remote and selected/unselected fill/border roles into each owned paint snapshot. Current physical storage membership selects the palette, including collection membership. A colour change clears both old and current copied cells before repaint; the viewport background keeps its saved grid colour behind the clipped image. This integration remains source-only until exact hosted native execution and PNG inspection.

The bounded file-size comparison radio update preserves the existing typed
query executor and all other predicate widgets. Main-owned predicate children
now require a visible, current binding before opening and cannot accept across
rebind or accepted exit. Their existing page-identity and lock checks remain.
The recorded default Enter path is supported; the separate global radio-Enter
preference and generic active-predicate editing remain outside this slice.
Supplied-value reconstruction is covered in the model and saved-default
reopening in the native owner. The documented reference TB text defect and
free-text parser limit remain. Structural predicate/Options parents stay
Partial and uncounted. The three selected filesize/hash leaves passed full
Linux execution and independent rendered review at `170ab0525`.

The new filesize/hash owner retires on actual Main-component disappearance
through a repeated 50 ms weak-owner check, or immediately on final Bound-owner
drop, rebind or accepted exit. Temporary hide and pending/declined exit do not
retire it. Passing tests retain child/slot/page/headless adapters before checking
automatic closure and stale input refusal; the private notice component is not
separately exposed. The actual Qt `parent_destruction` recording demonstrates
standalone QWidget.window() parent cascades for shown nonmodal filesize/hash
DialogEdit/FleshOutPredicatePanel children, with five wrappers retained per case.
It preserves all ten original hash fixture keys and unchanged blank predicates;
client Main survives. Client Main destruction, nested exec teardown and active
nested-warning destruction are not recorded. Native nested-notice teardown is
a separate safety boundary; the failed Qt nested-warning attempt earns no claim.

The inspected `hash-predicate-cleanup-warning-native.png` captures the actual
recorded four-section cleanup message, while `hash-predicate-warning-native.png`
remains the invalid-acceptance notice. Native warnings omit Qt's warning icon and
platform chrome; forced cleanup keeps the inline "You sure?" question. Typed
hash sets reconstruct in deterministic sorted order where Qt can preserve tuple
order; raw cleanup preserves first valid occurrence order. The TB text/parser
limits above remain. Only filesize and both hash leaves are signed off; generic
active editing, radio preferences, predicate parents/aliases and deferred
Windows/macOS receive no credit. Full exact-source Linux validation and fresh
independent render review passed: 346 signed off, 29 candidates pending.
Evidence (checkpoint `170ab0525`, in git history before 2026-10-08) preserves the standalone
Qt lifetime scope and failed nested-warning experiment without claiming parity.

The two archive/delete finish policies now reach selectable deletion scopes and
an owned 1.2-second multiple-button guard. The native finish and Forget questions
are modal layers within the existing filter canvas; Qt creates separate dialogs.
Secondary local-domain choices follow deterministic native service order, while
Qt obtains those secondary choices from set iteration; the page/all-local priority,
labels, scope counts and selected transaction remain equivalent. Arbitrary broader
archive/delete viewer/shortcut topology is not claimed. Stale replaced service keys
reject the entire transaction instead of selecting a replacement domain. Actual
Qt controls and 48 finish paths were recorded; source checks and authored tests
are separate from pending hosted Rust and exact-source native PNG review.

## Owned debug long-text producer

The finite Help/debug/gui-actions “make a long text popup” action now reproduces
both reference JobStatus publications, its five random words, 124 scheduled
text/title updates and 200 ms cadence. It uses Store popup jobs and the ordinary
native toaster rather than a separate debug display. The native producer is
owned by one main binding: accepted exit, rebind and owner destruction cancel
its timer and pending strings; dismissed cards release their future updates at
the next live boundary. Qt schedules independent CallLater setters that may
outlive a dismissed popup. Existing hidden-window backend updates continue,
matching Qt, and hidden owners cannot launch new sequences. Slint uses the
existing native font-derived popup width policy; Qt pixel geometry is recorded
without claiming identical font metrics. Other debug actions and broader popup
freeze/monitor/API families remain Partial. No MIME-mode reassessment or parent
completion is claimed. Native regressions are authored; hosted execution is pending.

Physical deletion now consumes the saved files-and-trash per-pair delay rather
than deleting an entire native batch without waits. The real Qt control uses
seconds 0–59 and milliseconds 0–999, minimum 20 ms, default 600 ms; raw imported values
are retained until Apply. Constructor truncation and exactly one acceptance
conversion match 16 actual staged/Cancel/Apply/reopen cases, including 1029 ms
displaying 1 s 28 ms and explicitly entering 1 s 29 ms saving 1029 ms. The native-wins
retained ClientOptions upgrade avoids silently replacing older saved waits.

Both explicit CLI purge and the daemon's physical worker commit a pair then wait
outside the writer, including after the final pair or a missing physical file.
The pass captures its preference once. Real re-add/import claims and shared-media
guards are rechecked for every admitted pair. Shutdown retires the owned worker,
wakes bounded wait slices and prevents later admissions; a current filesystem
call cannot be interrupted. Errors abort the pass and retain its failed queue
entry without undoing earlier committed clears. Actual Qt ordinary-delete
refusal is recorded and has no wait/queue clear. Corrupt native metadata raises
an error; reference-specific boot-long disabling and diagnostic text remain
separate broader maintenance behavior. Existing native 1024-pair/ten-minute
passes and broader scheduling/location-extension repair remain separate;
the finite normal-time admission controls below now reach these workers. No credit is proposed for those worker/maintenance parents.
This finite delay-control proposal requires exact hosted Rust/native validation
and inspection of its authored Options artifact; local Cargo/Rust execution was
not performed. All physical mutation evidence uses disposable authored/copied
fixtures, with reference source read-only.

Already restored local media only clears a stale deferred queue; it performs no
physical deletion and consumes no physical-pair wait. The reference clears those
queues on local re-add before its deletion loop.

## Radio Return policy and default-button delegation

The finite GUI/misc checkbox now has a typed saved default, legacy decoding and
old-imported-store fallback, independent staged saving, and live key consumers
in every current native radio list: filesize comparison, hash sign/type and
advanced deletion action/reason. Qt's EnterCatchingRadioButton reads the setting
on every Return/Enter press. True ignores the key to promote it to the dialog;
false delegates to QRadioButton's platform behavior. In all forty recorded Linux
modal cases, both branches ignore the radio event and the actual parent default
Apply accepts, including changes after opening. Native true uses its explicit OK
callback; false rejects to the actual parent bubbling/default route. This preserves
the observed outcomes without inventing suppression when disabled. Advanced
deletion no longer captures Return before its radio children can read the policy;
Escape still captures, and the custom reason LineEdit still accepts normally.
Hash TextEdit consumes newline before the default route. Other Qt/platform widget
fallback behavior is not asserted, nor are unrelated dialog families promoted.
Actual reference recording and Store/model/native regressions are pinned. The
October 7 rerun preserves all 40 recorded cases exactly; the new saved-disabled
Options capture and retained unforced-default regression passed exact-source
Linux execution and fresh independent rendered review at `32d9dbb74`.
Evidence (checkpoint `32d9dbb74`, in git history before 2026-10-08) approves exactly this
preference leaf. The Qt consumer image is
re-shown after acceptance, while the native consumer image records pre-key pixels;
neither proves key handling through pixels alone. No matching Qt Options PNG is
recorded; its staged/reopened state is captured in JSON. Native lifetime refusal
with retained components is not Qt object-deallocation parity. Windows/macOS
remain deferred, and no parent, alias, predicate or deletion leaf gains credit.

## User namespace grouping Add/Edit

The tag-sort namespace grouping Add/Edit controls now store the reference's raw
ordered values, including blanks, colon sentinels, whitespace, case and duplicate
entries. Their Enter Text and removal questions use owned native SessionDialog
children; field-scoped TagPresentation saves preserve concurrent sort, display
and rendering preferences. The existing sort consumer already implements first
matching namespace precedence and the colon fallback, and remains unchanged.
The queue's clipboard Paste action is still absent, so the broader grouping and
Options parents remain Partial. This slice does not claim the already implemented
nested file-sort parser or its tag-display chooser, generic predicate editing,
radio-Enter policy, aliases, or any parent. Actual Qt recorded 18 queue paths and
six downstream sort orders plus three real modal Enter Text handlers and both Qt
PNGs; Rust/native assertions and fresh PNG captures passed full Linux execution
and independent rendered review at `7c74c6171`.

The validated shared layout follow-up includes an actual blank-valid Add frame and
a populated Edit frame. The reference Enter Text PNG contains blank input;
the retained native Add-default frame contains `namespace`, a different valid
state. No matching populated Qt Edit PNG or pixel equality is claimed. Raw
values, stable identities, cancellation and concurrent-field saving remain
unchanged; the broader grouping queue/Paste and Options parents remain excluded.

The popup question label continues to wrap in the native client. Actual Qt `PopupMessage._text_yes_no` remains a single-line label at the same narrow/fixed width settings; the new `popup_question_layout.json`/PNG records that distinction and verifies every Qt action control fits within its card. The native layout repair preserves its existing wrapping while preventing the lower stop button from crossing the clipped card boundary. No Options or popup family completion status changes.

The two Files and Trash normal-time controls now reach actual automatic trash
and deferred physical-delete passes. Defaults and retained ClientOptions imports
are true, native preferences win, and Options saves only changed fields. A GUI
owner samples its existing live activity/API idle monitor immediately before each
pass; a daemon without GUI activity is normal time. Idle bypasses either unchecked
normal-time flag, as Qt does. An admitted pass is not cancelled by a later flag
edit. Explicit CLI purge remains an explicit command rather than an automatic pass.

GUI maintenance runs off the UI thread, with at most one worker of each kind.
Rebind, accepted exit and last-owner drop cancel the old workers, wake physical
waits and reject late reports; a declined exit leaves them live. Trash checks
shutdown before each eight-file group, while physical deletion retains its per-pair
writer admission, current-storage/import/shared-media checks, durable queue clear
and outside-writer captured delay. A current filesystem call or admitted group
may finish. Errors stop a pass and are retained as owned diagnostics.

This is bounded gate parity, not the broader maintenance scheduler: existing
256-file trash writes and 1024-pair/ten-minute physical passes, queue wakeups,
reference inter-group trash pacing, CPU/system-busy/global mouse activity, boot
error disabling and location-extension repair remain Partial. Actual Qt entry,
mid-pass settings and shutdown paths were recorded with an owned synthetic queue
transport; physical native tests use disposable copied media. Authored Rust/native
regressions and one Options artifact await hosted execution and render inspection.
No local Cargo/Rust validation was run; no parent completion is proposed.

The delayed debug-popup action reuses the main binding’s owned producer instead of a process-wide background scheduler. Its clock is monotonic and each launch has a five-second deadline; event-loop delivery can occur later. A weak single-shot timer follows the nearest deadline, capped to the existing 200 ms liveness/dismissal poll, preserving long-popup pruning. Cancellation on GUI retirement is explicit; already-published completed jobs remain independently dismissible. The real Qt recorder uses the genuine scheduler and real elapsed observations, while native authored regressions use an owned deterministic clock; these are distinct evidence boundaries, with native runtime/rendering still hosted-only. Other Debug actions and import-favourites deletion’s recorded single-row reference exception remain outside this leaf.

The automatic maintenance binding has a private shared retirement owner: dropping the final Bound clone
permanently cancels its workers even if the MainWindow callbacks or a public
Control remain retained. A dropped MainWindow is detected by its weak-owner timer
or the next poll; callbacks never substitute a successor window. An authored
held-wait regression keeps the emitting main and Control alive, drops each Bound clone,
checks the remaining queue and lets only a fresh binding consume its next pair.

The delayed new-page debug action preserves Qt’s Help-menu-construction location
snapshot (rather than rereading it at trigger or delivery), current notebook at
delivery, and current default tag service. Actual Qt scheduler observations and
PNG are separate from native deterministic-clock regressions, which have not run
locally. Native binding retirement disposes pending work permanently. The
separate “refresh pages menu in five seconds” action remains absent and unclaimed:
the native Pages menu already regenerates Store/page facts on each opening, so
this slice does not invent a refresh callback or promote that action, its parent,
or broader diagnostics families.

## Live wheel policy for represented menu choices

The native GUI now reads the saved default-enabled MenuChoiceButton wheel
preference per physical event. It cycles one choice by vertical sign, wraps,
handles horizontal/zero-y events, and preserves single-choice signals and empty
choice consumption. The shared wrapper delegates pointer expansion and popup/key
selection to the existing Slint ComboBox. Its front wheel handler prevents that
widget's independent focused-wheel behavior from bypassing the policy: ignored
wheels temporarily disable the child during dispatch, then the containing handler
restores it synchronously and rejects to the actual parent scroll area. No timer,
process-global mutable preference, copied standard widget or new menu engine is
introduced. Store import/load uses typed-native precedence over retained legacy
ClientOptions, and staged Apply/Cancel preserves concurrent other settings.

Only actual represented Qt MenuChoiceButton counterparts are wrapped: media
type and order (including the actual Qt container wheel producer), Options tag-sort controls and
live ManageTags and manual-export tag sorting. Other ordinary ComboBoxes remain unchanged. Qt's absent
native duplicate-filter grouping/potential-duplicate sort, metadata-importer
tag-display and inline main/viewer TagSortControl surfaces remain outside this
finite control scope and their broader families stay Partial. The per-row Options
text/count-order memory correction is necessary reference behavior, with zero
additional completion credit. The one original wheel-preference leaf remains
Partial with zero completion credit; no GUI/options parent, generic ComboBox or platform-menu credit.

Actual Qt recording covers eleven handler cases, ten live TagSortControl transitions,
three media-order events, nine represented media-type events with all 33 flat
identities, staged defaults/Cancel/Apply/reopen and a saved false
legacy tuple. The offscreen QWindow transport did not automatically forward an
ignored child wheel to QScrollArea; the recorder explicitly delivers that ignored
event to the unchanged real parent viewport and discloses this adapter. It is not
an attestation of automatic Qt propagation. Authored native regressions use
physical wheel/pointer/key events, actual Options ScrollView bubbling, real query
and tag-row consumers, and owner retirement; their execution and exact-source
PNG inspection are pending hosted CI. Pointer popup-row probing is bounded to a
160px band covering the native two-row menu across widget styles and retains mandatory exact
selection/results assertions.

The next wheel-test follow-up replaces the small resize readiness workaround
with an idle interval at the original viewport. Slint 1.18.1's Flickable can
retain a wheel-routing timestamp for 800 ms even when content is clamped and
no animation is active. Pumping real timers/layout for at least 810 ms tests
one distinct subsequent gesture without retrying input or changing assertions.
This source-supported precondition does not prove the earlier failure's precise
cause or immediate hide/show recovery. Full Linux run `37618131717` passed
this finite after-expiry precondition; no new wheel completion is claimed.

The actual Qt media-type Random roundtrip is recorded separately as a remaining
limitation: SHA-256 hash sort (system20) ASC → Random (system4) → hash ASC
retains the hidden lexicographic/reverse lexicographic choices. Native controls
show Random order choices and infer labels from the current sort, so they cannot
restore that retained hidden order on return. The successful non-Random type
consumer paths do not establish full MediaSortControl parity. No completion
claim is made for the preference, absent sort surfaces, generic ComboBoxes or
parents. Final actual Qt run was 2026-10-05 14:05:36–38 UTC; the two Random
steps remain reference-only evidence rather than passing native parity tests.


The cookie/header Client API notification preference reaches the actual native
routes and ordinary finished Store jobs, without adding a second popup scheduler.
It preserves the recorded reference quirk: an altered-only header request shows
“Headers sent from API:” without altered details; altered lines appear only when
a newly set header is also present. Failed or no-op requests do not publish a
success notification; accepted preceding header changes survive a later missing
entry error. Existing network request validation remains unchanged.
The Qt recording invokes genuine access-key establishment, permissions and
resource handlers on a copied client, rather than an HTTP socket; native authored
regressions exercise the real authenticated Axum router and owned Slint toaster.
Natural five-second strict expiry is replayed at Store/API level; the native
refresh regression advances persisted deadlines to verify live removal without
waiting on wall time. Broader toaster freeze/monitor/position and network backend
families remain Partial. Hosted exact-source Rust/Clippy/native execution and
three authored PNG inspections are pending; no local Rust validation was run.

The three image-cache controls govern real decoded full-resolution raster reuse,
not the preview's separate 64 MiB per-page accepted-frame snapshots or a viewer's
current source/resize buffers. Accounting preserves Qt's pre-decode RGB estimate,
loaded-footprint adjustment at access, strict admission equality, one-item soft
overflow and strictly older last-access expiry. Raster references are shared
without copying their pixel vectors; presentation references survive eviction.
The cache is owned by one main GUI binding, not a process-global controller; filters
opened independently by auto-resolution own their own policy-bound cache. Existing
duplicate pair prefetch warms this cache and retains no separate future raster
store. The total prefetch percentage, controller-wide sharing, image tiles,
and complete Qt scheduling/rendering families remain Partial and
receive no additional credit. Native failed full decodes use an uncached poster
fallback instead of retaining Qt's synthetic error renderer. Injected public
preview decoders keep their existing owned test/backend contract independently
of normal decoded-cache admission. The screen-count caption is omitted when the
backend has no monitor information (including the headless adapter); the pixel
budget remains available. Runtime/native render validation remains hosted-only.


Force idle mode has a real current-binding menu/Monitor consumer, but remains
Partial. The reference publishes `wake_idle_workers` on both toggles and subscribes
database maintenance and repository synchronisation to that topic. Native owned
idle-aware DB/repository wake subscribers, CPU/system-busy monitoring and the
reference’s `idle_started = 0` very-idle classification are not implemented by this
slice. It does not emit a fabricated wake event or reset trash/deferred/autosave
deadlines: actual Qt trash does not subscribe to force-idle wake, and deferred
physical deletes subscribe to their separate new-delete notification. These
existing native jobs consume the changed classification at their scheduled entry;
an already admitted pass keeps its snapshot. Runtime override state belongs to
the main incarnation and is not imported/persisted; shutdown/retirement wins over
forced idle. The recorder runs the genuine QAction and controller/worker bodies
with private clock/force globals and synthetic worker database transport, leaving
reference source/media and shared clocks unchanged. No local Rust/Cargo validation
ran; hosted execution/rendering is pending and no completion is proposed.

## Popup toaster minimized freeze (Partial)

The one original minimized-toaster control is implemented for genuine available
window-state signals, with typed-native precedence over retained ClientOptions,
legacy import, staged Apply/Cancel/reopen and field-scoped saves. Its live UI gate
preserves cached rows, summary, construction-time widths and pending admission;
Store producers and strict dismissal deadlines continue while frozen. Hidden UI
freezing is a required consumer correction with zero additional credit. The
existing GUI-incarnation retirement and shared binding ownership remain; no new
background timer or process-global state is introduced. Legacy dismiss/pause/
cancel/show-files/traceback actions now share weak visible/minimized/active input
guards, and keyed job actions retain their exact GUI owner checks.

Windows/macOS/X11 Winit reports actual minimized state. Wayland returns None;
that unavailable signal is retained explicitly and does not fabricate focus,
occlusion or minimized status. Headless regressions drive the genuine Slint
software-window minimized property, not an OS event attestation. Other-display
freezing still needs a global cursor-monitor signal unavailable through the
current backend and remains Missing. The broad hide/freeze family is unclaimed.
Exactly one original concrete Missing→Partial improvement, zero completions or
parents, is proposed.

Actual Qt 2026-10-05 14:26:46–48 drives unchanged private PopupMessageManager
AddMessage/REPEATINGUpdate under genuine Qt show/hide/minimized states, including
an actually unfocused window that still updates. Constructor background timers
are captured for manual ticks; held integer time and an explicitly due private
job regular checker expose strict expiry without changing the global floating
scheduler clock. Two Qt PNGs were individually inspected. Native retains its
existing bulk expired-row reconciliation rather than Qt's one-card-per-tick
removal cadence. Three historical setup show() calls were added to the existing
popup replay and session-warning owners; every assertion/deadline is unchanged.
All new Rust/native regressions and the restored-toaster native PNG are authored
only, with hosted physical/platform/runtime/render verification pending.

The finite FFMPEG call-timeout preference reproduces the reference subprocess
runner’s three-second communicate/check slices: a stored/displayed integer n
supplies ceil(n/3)×3 seconds to bounded default-configured calls. A saved value of
1 therefore permits a two-second call and times out a four-second call near three
seconds. The immutable deadline is captured before each subprocess; explicitly
configured `Ffmpeg::timeout(Duration)` retains its original precise API behavior
and wins over the Store provider. Streaming frame reads keep their existing fixed
per-chunk timeout and Drop kill/wait ownership; no player reuse/stream policy is
claimed. About preserves its pre-existing unavailable-version UI on timeout,
rather than showing the reference’s diagnostic path string. This records a real
local executable transport, not a codec benchmark or network request. Other
FFMPEG executable-discovery controls and broader media playback remain Partial;
only the original call-timeout leaf is proposed conditionally on hosted validation.
The deadline reader is shared by all current Store-aware GUI/model FFmpeg
construction paths, including review/duplicate/parser/folder helpers. The Store
keeps a weak self handle solely to support existing borrowed APIs; its database,
snapshot, construction ordering and ownership stay unchanged, with no new pools
or strong self cycle. Non-Store helper APIs keep default tools, and explicitly
configured executable/fixed-deadline APIs remain available. The new decoder
regressions use disclosed POSIX FIFO executable transports, not assertions of
codec correctness; platform-specific execution awaits hosted Linux/macOS tests.

The selected thumbnail clear-deletion-record action uses the existing scoped
local-file writer, distinct from the global all-files service action. Qt captures
physical-deleted flat media before confirmation and writes 64-record packages;
the native model preserves those identities, order and independent commits. A
file newly deleted during confirmation stays outside that plan; a re-added file
keeps current membership. No filesystem deletion or queue cancellation is added.
The native main additionally refuses retained hidden/retired/binding-replaced or
different-current-page callbacks, including a tab departure/return, and
blocks its owned advanced-deletion child. Native failures use the existing main
question dialog with a no-op acknowledgment, keeping the error visible across
refresh without retrying the writer; Qt's modal question ordinarily prevents such
synthetic dispatch. Both recorded old/default thumbnail menus expose this action;
no unsupported viewer action or broader media-context parent is claimed. Actual
Qt recordings completed 2026-10-05 15:27:50–51. The copied fixture's sandbox-denied
Client API listener logged a nonfatal startup warning; these GUI/SQLite recordings
make no socket/API attestation. Main now supplies the reference's clickable
yes/no choices through its existing answer callback, retaining keyboard answers.
The new pointer and key regression covers the captured record set, complete
relevant table state, physical queue, hidden answer refusal and a held press
after processed Escape retirement before a usable successor answer. It does not
claim unobserved atomic replacement or generic question ownership parity. The
reference image shows the menu, not a matched confirmation frame. The new
controls and capture passed full Linux run `37624387284` and fresh independent
rendered review. Only the selected thumbnail clear-deletion-record leaf gains
credit. Evidence (checkpoint `1c2b1afaf`, in git history before 2026-10-08).

### Viewer image-prefetch controls (source proposal, runtime pending)

The three original concrete speed/memory controls—per-viewer cache percentage,
previous count and next count—now reach the actual media viewer, archive/delete
filter and duplicate filter through the owned decoded-raster cache. Actual Qt
recording contains 78 circular neighbour orders, five control save/reopen cases,
six real image-renderer readiness/budget traces, six finished-only atomic flush
boundaries, five filetype display-action cases, and shown/hidden Canvas calls.
The supporting Qt controls PNG was individually inspected. Equality is allowed
by the prefetch planner but excluded by strict cache admission; successful
uncached equality decodes can consequently repeat on readiness, as Qt does.
Ready accesses recount actual RGB/RGBA bytes, unknown-resolution misses stop the
ordered pass, and a blocked first candidate does not admit later small files.

This is the represented GeneralImage full-resolution raster path. Qt's global
renderer object graph, image-project codecs, GPU/tile caches and video renderer
prefetch remain broader Partial boundaries. The native per-owner warm worker
uses the existing disk decoder and shared Arc cache; current native rendering
remains synchronous and can perform an independent duplicate decode while warm
work is pending, rather than adopting Qt's shared asynchronous current renderer.
Decode failure keeps the native blank/fallback behavior, without introducing
Qt's error-placeholder renderer. Current presentation and accepted preview-page
snapshots are not prefetch-budget bytes and are never evicted by warming. No
prefetch family, tile/delay/duplicate-count control or parent credit is proposed.
The three control proposals are conditional on independent source review and
exact hosted Rust/native/physical/rendered validation; canonical coverage is
unchanged.

The debug fetch action has an owned native response window and system save
picker rather than the Qt modal questions. Its progress attachment remains the
shared native display-only download row: the reference's embedded stop/cog is
not claimed. The native popup's own stop reaches the actual Job cancellation,
while broader network-control/cog parity remains Partial. Native exception text
comes from the existing Rust HTTP engine. Each request uses the existing
GUI-local engine pattern rather than joining a separate daemon's running jobs;
this does not establish shared-daemon global scheduling parity. Only the original
“fetch a url” action is considered for conditional first-pass scope after review
and hosted validation, with no parent/network-control-family promotion.

Headless cleanup now requires an explicitly retained `headless::Windows` guard,
marked `must_use`, until the UI scope ends. The former thread-local fallback hid
components during TLS destruction and could release the last Store, whose writer
Drop joins another thread. Windows holds the loader lock during TLS destructors,
so that synchronization is prone to deadlock (Rust LocalKey platform-specific
behavior). The fallback is removed on every platform; all 39 discarded initializer
call sites at Third3f25 now retain a local guard. The other initializer/helper
scopes were inspected: no window factory keeps a collector only until returning
a window. Normal collector-clone ownership and Store durability are unchanged.
The former discarded-collector lifetime regression now explicitly drops its
collector before thread return, retains every Store/worker assertion and deadline,
and proves the visible component is already released. A Windows-only five-minute
CI step runs the three lifetime tests with uncaptured progress before the full
default-parallel suite. The obsolete Windows run's last completed test does not
identify its blocked test, and this source risk is not proof of that run's exact
cause. No local Rust execution, mutation run or completion credit is claimed.


The scheduled file-maintenance review implements its current-work tab using the
existing 27 native runners. New-work search, quick selection and scheduling are
still missing. The native review uses an inline owned yes/no confirmation; Qt
uses its modal question dialog. Gauges advance immediately before each physical
job, while committed file results drive thumbnail facts and redownload delivery.
Same-owner Clear/Refresh commands are drained between fetched batches before new
work is read, matching the reference's batch lock boundary; the exclusive native
physical lease stays held so this metadata-only Clear does not race file work.
Ordinary daemon/CLI passes defer immediately on contention rather than waiting
uncancellably. GUI force waits remain cancellable. No UI disk work or joins are
introduced, and each redownload URL is attempted independently with its own error.

This exact original Missing leaf remains Partial with zero completion credit:
reference count Refresh can publish while a physical batch is still running,
but the native actor services it at the next batch boundary. An independent
process's physical pass still delays native Clear until its pass lease is free;
Qt's manager releases its local lock between batches. Native publishes the
cancellable waiting job before physical admission; Qt first publishes after
admitting its batch. Broader backend notification/error presentation and
scheduler policy remain unclaimed. Rust/native execution and exact authored PNG
inspection are pending; no canonical ledger, parent or scheduling/search claim.

The debug current-session reload uses a unique private immutable snapshot row,
not the reference's fixed user-visible temporary named session; concurrent reloads
cannot overwrite one another's captured tree. Saving/loading runs off the UI
thread and temporary rows are removed even when delivery is retired. An in-flight
Store transaction completes and cleans its slot after retirement, but its reply
cannot change pages. Snapshot capture and final reconstruction use the existing
synchronous Store boundary on the UI thread; broader asynchronous session/large
library optimizations remain outside this one debug action. Qt's observed first
page/first-child and empty-thumbnail-selection reset is retained. The neighboring
manual save-last-session action and wider debug GUI/style families remain unclaimed.

## Database maintenance entries

- The GUI process runs no file-maintenance loop; hydrus-cli's daemon does, and
  the Database menu's "work file jobs during idle / normal time" items set the
  flags it reads. The tests run the production pass the loop calls, not the loop.

- The native store keeps fewer derived caches (ADR-6), so each maintenance job
  regenerates what serves its purpose: the tag storage/display counts (one
  rebuild serves "all", "just pending" and "missing file repopulation"), the
  subtag search indexes (global, whichever tag service is chosen) and the
  in-memory sibling/parent graphs. Analyze is SQLite's `ANALYZE` (full) or
  `PRAGMA optimize` (soft). Orphan tables are per-tag-service tables whose
  service is gone.
- Local hashes cache, local tags cache, service info numbers, total pending
  count, similar files search tree, repopulate truncated mappings tables,
  resync combined deleted files and clear orphan hashed serialisables ask
  the reference's questions (and which service, where it asks) but find
  nothing to do: the native store has no such caches or separate tables
  (pending counts and service numbers are counted live; the similar-files
  index is built per search). They show the popups the reference shows on a
  client with nothing wrong ("Done with no errors found!", "Done! Rows
  recovered: 0", "No orphans found!").
- Get tables using definitions works on the native schema; the reference
  v688's read raises `NotImplementedError` from one of its modules, so it
  shows an error there. Its lines have no schema names (one database file).
- Recovering orphan file records doesn't open a page of the recovered files.
  Resyncing tag counts reports "N desynced tag counts in SERVICE!" per tag
  service, where the reference reports surplus or missing files per
  file/tag-service cache. Fixed invalid tags aren't written to a log.
  The popup does not count tags while it works ("Scanning tags: 60/60", "Fixing bad tags: n/6" in the
  reference); it shows only the closing line, which matches the reference.
- The jobs show their result popups but no step-by-step progress text, and
  can't be cancelled once started.

These Database menu entries have no native counterpart, because the native
store keeps none of the reference caches or tables they rebuild (ADR-1 in
`ARCHITECTURE.md`): regenerate > total pending count, service info numbers,
local hashes cache, local tags cache, similar files search tree, the three tag
display mappings cache entries, tag siblings and tag parents lookup caches;
check and repair > repopulate truncated mappings tables and resync combined
deleted files; clear orphan hashed serialisables; review deferred delete table
data; and the two "work deferred delete jobs" switches. Each asks the
reference's question and reports a clean run (the switches are saved but
change nothing). They are marked out of scope in `docs/rust/tracking/`.

## How boned am I?

- The search panel is a domain list and a typed tag/system predicate box (as in
  file history), not the reference's full read autocomplete with its results
  list; "all files ever imported or deleted" isn't offered as a domain.
- The files table is laid out as text columns rather than Qt's grid.

## File maintenance > add new work

- The search is a typed tag/system predicate box (as in file history), not
  the reference's read autocomplete, and always searches the default local
  file domain; there is no domain or tag-service button.
- The description and "Jobs added!" show in the tab rather than as message
  boxes.
- The reference's autocomplete can't be typed into headlessly, so its narrowed
  searches (system:archive, system:inbox) are recorded by setting the search
  context; the counts are replayed through hydrus-rs's typed box. A search that
  can't be read has no reference counterpart to record.

## Review current sibling/parent sync

- hydrus-rs applies siblings and parents as it writes, so there is never
  work to show: every service reads as synced and "work hard now!" never
  appears. Repository "waiting on" lines can't arise without repositories.
- Retired and hidden review callbacks cannot change service memory or refresh;
  an old Close/X cannot dismiss its successor. This ownership repair does not
  add the reference's background sync work or progress controls.

## Simple downloader formula list

- The "to pngs" panel names each png by its formula's name as the reference's
  does, without making the name safe for the filesystem (a name with a `/` in
  it fails to write, as it would in the reference).
- The defaults' order in the reference follows its static folder's listing, which
  the filesystem decides; hydrus-rs's is fixed.

## Auto-resolution rule export and import

- Rules and comparators export in the reference's serialised form, as its
  lists write them (replayed against `oracle/fixtures/rules_exchange.json`).
  Where hydrus-rs keeps less than the reference, the reference's defaults
  are written: a file search's search type and "search complete" flag, a
  metadata conditional's location and tag context (combined local file
  domains, all known tags), merge options without the services that merge
  nothing, and note import options' unused settings. A rule's id is its
  database id, or a negative number for a rule not yet saved (the reference
  replaces it on import). An OR predicate keeps its members in the order
  hydrus-rs holds them; the reference sorts a new OR by its text.
- What a typed predicate leaves open is settled as the reference's parser
  settles it: a service named is written by its key, viewing stats on the
  default canvases name the "interesting" canvases, "rated" and "not rated"
  on an inc/dec service are "> 0" and "= 0". An age's minutes and seconds
  (which hydrus-rs's parser takes and a hydrus without `dateparser` does
  not) join its hours, rounded, as the reference's `dateparser` path rounds
  them.
- Two predicates are not exported: a URL class rule (hydrus-rs keeps the
  class's name, the reference the class) and one naming a service the client
  doesn't have. The export says "Problem exporting!" and why (hydrus-rs
  only); the reference never fails here.
- The rule editor shows a rule's two searches as text, a line each, where
  the reference has search widgets (the metadata comparators have the
  reference's search). A line left as shown keeps its predicate as it was,
  so OK on a rule leaves it as it was; only a line typed or changed is read.
  Some lines as shown don't read as the same predicate if typed again: a
  namespace ("series:*anything*") reads as a wildcard, a wildcard's
  "(wildcard search)" note becomes part of it, an OR line reads as a tag, and
  "≈ 600 ±15%", file relationship counts, "similar to 1 files" and "no
  character tags" don't parse. Type them as the Client API takes them: a
  namespace as `series:*`, a wildcard as `character:sam*`. Lines that read
  the same (two "similar to 1 files" with different files) are told apart
  only by their order: taking the first out keeps the first's predicate and
  drops the second's.
- Imports also read the hydrus-rs JSON earlier versions exported.
- The comparator lists (a rule's, an OR's and an AND's) take several rows,
  as the reference's do; "edit" edits the first selected rather than each in
  turn, and "delete" deletes the selected without asking "Remove N
  selected?".
- An image on the clipboard isn't read (use "from png files"; the
  clipboard-bitmap exchange is deferred, DECISIONS.md 2026-10-08).
- A clipboard that can't be read at all (not an empty one) is said under
  the reference's `DataMissing` title with hydrus-rs's error; Qt never gives
  the reference that case.

## Options kept but not used

- These Options rows are kept and edited, as the reference keeps them, but
  nothing in hydrus-rs reads them yet: the REQUESTS_CA_BUNDLE
  switch (hydrus-rs uses its own TLS roots), drag-and-drop export (no files
  can be dragged out yet), the Qt-only gui misc and frame switches, the
  integer locale switch, the hide-page signal, the URL drop page switch (see
  below), mpv's
  legacy mediator, player reuse and setGeometry switches, every QtMediaPlayer
  row, system FFMPEG and PIL (hydrus-rs decodes images its
  own way), the other-display popup freeze (hydrus-rs's popups sit inside the
  main window, not in a toaster window of their own that could be frozen from
  another display), the self-sizing media viewer rescue padding (there is no
  self-sizing viewer), the image tile cache (hydrus-rs renders whole
  images), the file system wake wait,
  the related-tag search durations are read (see Manage tags, below) and the
  file lookup scripts switch (file lookup scripts are out of scope, below).
- The mpv box lacks the audio device fetch button (it needs a running libmpv);
  the QtMediaPlayer box lacks its device choice and fetch button. The tag
  suggestions page lacks the favourite file lookup script choice (there are
  no lookup scripts). The style page isn't offered: Slint has no Qt styles or
  stylesheets.
- The ratings page's example inc/dec rectangle has no middle-click counter
  entry.
- The mpv.conf chosen in the mpv box goes over the database's `mpv.conf` on
  OK, as the reference's does. mpv reads it when a player is made, so a
  running player keeps its old one (the reference reloads it in place).
- The preview window's top-right hover shows a file's ratings (likes along one
  row, each numerical on its own, inc/decs along one row; background drawing
  rounds the sizes, the popped-in hover cuts them off, as the reference's
  two code paths do), its inbox and trash icons, locations and URL names as
  text. A numerical rating is as wide as its stars: the reference's fraction
  text beside them is not drawn there. URLs can't be clicked there,
  and the cog menu of the reference's hover does not exist.
- The duplicates filter's hover floats over the canvas' right edge, always
  while pinned and on mouseover otherwise, as the reference's does. There is
  no cog menu to flip the pin from the hover itself.
- Frame locations: a child window opens at its parent's top-left (less the
  padding), centred on it, or where the mouse is, and grows toward the main
  window by its gravity, as `SetInitialTLWSizeAndPosition` does, taking the
  main window's title bar and borders off its size where winit reports them.
  Winit cannot read the pointer outside the application's windows, so "mouse"
  uses where the pointer last was over one of hydrus-rs's windows, else the
  centre of the main window. The main window, the media viewer, the Options
  window, the fourteen windows with frame keys of their own and the choice
  dialogs (`quick_select_dialog` for a choice among buttons, `quick_yesno_dialog`
  for one with a "no") consult their frames. The reference's
  `quick_entry_dialog` and `deeply_nested_dialog` are not told apart from
  `regular_dialog`: hydrus-rs has no single text-entry dialog or nested-editor
  frame to hang them on, so editing those two rows reaches nothing. The
  Options window is placed before it shows, and again once shown when its own
  size was needed to grow from.
- The reference's `OpenListButtons` (Go To Page) is a frame that keeps its
  geometry on any close; hydrus-rs's choice dialogs keep it only when a
  choice is made, as the reference's `SelectFromListButtons` dialog does.
- Frame locations editor, not yet proved: the remembered place of a window
  (a headless window has no readable place, so only the arithmetic of
  `windows::placement` and the off-screen rescue are tested, not a window
  opening at it), and the `quick_entry_dialog` and `deeply_nested_dialog`
  rows, which reach nothing. `audit-options-gui-frame-locations-edit` stays
  partial and untagged for those reasons.

- Idle from input outside hydrus-rs's windows: the reference learns that the
  mouse moved elsewhere by polling the global cursor position. winit cannot,
  so hydrus-rs asks the desktop how long ago it last saw any keyboard or
  mouse input (sampled once a second on a thread of its own) and counts that
  against both the user and the mouse idle timers, since the desktop cannot
  say which it was. So typing in another program holds back "only autosave
  during idle time" (and other idle work), which the reference's cursor
  polling would not. On Linux the sources are GNOME's
  `org.gnome.Mutter.IdleMonitor` on the session bus (X11 and Wayland) and,
  on an X11 session, the X server's screensaver extension. A Wayland
  compositor without the Mutter monitor (KDE, sway, Hyprland and the like)
  has neither, so only input to hydrus-rs's own windows and the Client API
  counts there, as before this change; XWayland's screensaver time is not
  used because it sees only input to X clients. Windows and macOS have no
  source yet.

## Review vacuum data

- hydrus-rs has one database file (listed as "main"), not the reference's
  four. It vacuums in place with SQLite's `VACUUM` while every store
  connection is paused, rather than vacuuming into a copy and swapping it
  in with the connections closed; the effect on the file is the same.
- The window opens directly, without the "loading database data" popup.
- The review is replayed against the reference on made-up database sizes
  (`oracle/fixtures/vacuum_review.json`). The reference writes the names of
  the chosen files and vacuums each; "do it" here always vacuums the one
  file, so the file list is not compared. Where "can vacuum?" says no, the
  reference's vacuum button is off, as it is here; nothing is asked in
  either. The row order, column headings, button label and window title are
  not recorded.

## Delete lock, importers and the trash worker, as rechecked

- The delete lock's reinbox options are checked for the duplicate filter's
  "this is better, delete the other" on a first pair and for "approve" in the
  auto-resolution review window; the custom action's deletes and fully
  automatic runs use the same code but are not separately replayed.
- An importer re-reads the file handling settings (transparency level, comic
  book detection, permissions) at each import; the reference applies them
  once, on Options OK.
- A trash pass deletes in groups of eight, oldest first, including files
  already in the trash when the limit is set.
- The wait between physical deletes (Options > files and trash) is read at
  the start of each pass and waited after every file and thumbnail pair, the
  last included. The reference's maintenance loop decides when a pass runs
  (idle or normal time); the daemon here keeps its own cadence of up to 1024
  pairs a pass and ten minutes between passes, so only the waits within a pass
  are compared with the recording.
- Typing 0 s 0 ms into that control leaves 0 in the dialog's draft until Apply
  saves the 20 ms minimum; the reference's field shows 20 ms at once. Other
  typed values (clamped to 59 s and 999 ms) match its fields exactly.

## URL drops

The reference takes a URL dropped on its window (from a browser's address
bar or a link) and imports it, switching to the page where it lands if
Options > importing says so. hydrus-rs can't receive one on Linux: winit
0.30's X11 drag and drop asks only for `text/uri-list` and drops any URI
that isn't `file://` as an unexpected protocol, delivering nothing
(`winit/src/platform_impl/linux/x11/dnd.rs`), and its Wayland backend has
no drag and drop at all. A dropped URL therefore does nothing, and the
switch-to-page row (`audit-options-importing-drag-and-drop-when-dnding-a-url-onto-the-program-switch-to-the-page-where-it-lands`)
is kept but not read; the leaf is untagged. Taking URL drops would need
winit to hand over the dropped text, or an XDND handler of hydrus-rs's own.

## mpv options on open players

- A player already open takes changed mpv options (loop playlist, audio
  device) within half a second of Options OK, checked from its frame timer,
  where the reference's `notify_new_options` updates it at once.

## Idle-time maintenance

- The GUI publishes its idle state to a marker file the daemon reads; without
  a GUI (or once it stops publishing for 15 seconds) the daemon works in normal
  time. Idle time doesn't wait for the reference's two-minute boot delay beyond
  what the GUI's own idle check already applies.
- CPU use is read from Linux's `/proc/stat`; elsewhere "CPU busy" is never
  shown. A busy system reaches the status bar and, as in the reference's
  `GoodTimeToStartBackgroundWork`, holds idle-time file maintenance and
  idle-time auto-resolution (the daemon reads it from the idle marker; they
  do not fall back to normal time). The potential duplicates search does not
  wait for it, as the reference's does not. "Just woke from sleep" is not
  part of that marker: it does not hold them.
- Similar-files search packets search 16 files at a time until the packet time
  passes, so a packet can run over by one batch.
- Nothing wakes the daemon's worker loops from the GUI's process, so where the
  reference sleeps ten minutes until woken by new work, auto-resolution (no
  rule with work left) and file maintenance (no job due) check every minute.
  Throttled or held file maintenance asks again every second while a job is
  due, as the reference does. A rest between packets is never shorter than a
  tenth of a second (a 0% rest). With no files to search, the search holds 30
  seconds rather than resting by its percentage.
- The status bar has no "hydrus busy" or database activity fields yet.

## Thumbnail manage > maintenance

- "Do it now" queues the job for the selected files and restricts immediate
  due work to that captured selection. If another physical-maintenance worker
  holds the lease, the queued work is deferred. There is no popup of its
  progress, and the focused file isn't cleared from the preview first.

## Shutdown maintenance

- The shutdown work is analyzing the tables due; there is no repository
  processing (remote repositories are out of scope). It runs on the UI thread
  before the window closes, without the reference's exit splash or its cancel
  button. The native schema has its own tables, so "analyze N table_names"
  counts differ from the reference's on the same library (391 on `basic` in
  the reference); FTS virtual tables are never analysed.
- Restart is offered on every platform (the reference hides it for frozen
  Linux builds).
- Exit asks what the reference asks (`oracle/record_file_menu_exit.py`): the
  "very little free space" question first (the database drive's free space
  against half the database size, between 64MB and 5GB), then the exit
  question, which becomes the pages' dialog (with the "Importers will save
  and continue their work on the next start." paragraph) when a downloader
  page is still importing. The exit question's 15-second auto-yes is a timer
  in the window; the reference also counts it down in the dialog's title,
  which hydrus-rs does not. The question is shown over the main window rather
  than in a dialog, with the recorded title above its text and the recorded
  button labels. The exit's free-space sum counts the `*.db` files in the
  database directory, as the reference counts its own.
- Restart is proven by a stand-in program started with the client's
  arguments, not by relaunching the real binary (DECISIONS.md, 2026-10-14).

## Content undo

- Only archive/inbox (thumbnail, viewer and filter actions through
  `media_actions`) and Manage Tags' applied changes are recorded; tag changes
  made elsewhere (write-tag menus, filename tagging, migration) are not yet.
  A content package listing several actions or services names them sorted,
  where the reference's set order varies.
- **Manage Tags' changes can be undone; the reference's cannot.** The
  reference's dialog commits with `WriteSynchronous`, which goes past its
  undo manager (only `Write( 'content_updates', … )` reaches it), so after
  tagging its undo menu offers nothing, or the action before. The manage
  tags flow (`oracle/fixtures/flow_manage_tags.json`) shows it, and
  `tests/gui/manage_tags_undo.rs` checks what hydrus-rs's undo and redo
  do to the tags; whether to keep this is the owner's call.

## Per-filetype media handling

- "add" chooses the filetype from a column of buttons rather than the
  reference's filterable list. The editor offers mpv whatever the client's mpv
  availability, and shows no mpv/QtMediaPlayer advice beyond the reference's
  intro text.

## Duplicates page filtering

- The pair searches are typed predicates (as in file history), not read
  autocompletes, and keep the page's file domain.
- The pair count is the reference's fragmentary count (play/pause, refresh,
  restart on change, the estimate stop, the starts-paused option, the cog's
  three items, blocks sized by the time they take), with these differences:
  the count line's tooltip text is not shown (Slint has none); the file
  searches are run once for each search and the blocks are filtered in memory,
  so the low hit-rate optimisation only decides to search all that is left at
  once, which is what it does in the reference; pairs the filter or "set"
  buttons change while the count runs are not subtracted from it (the
  reference's `NotifyPotentialDuplicatePairsUpdate`), so the count is of the
  pairs as fetched until it is refreshed or restarted. The rule editor's
  search fields have the same counter (and share the cog's stored options).
- Setting the shown files' relationship applies each pair once with the default
  merge options; the reference runs its merges twice so content propagates
  between all files.

## Help > debug actions

- "make some popups" leaves out the reference's auto-account creation popup,
  which it makes only when the client has a tag repository (hydrus-rs has
  none). The network-job popup holds a job with no engine yet, as the
  reference's does, so its control shows nothing.
- The "modal" popups open a dialog of their own (see "A modal popup's
  dialog" above); the debug action's cancellable one counts down in it.
- "reset multi-column list settings to default" asks, then has nothing to
  reset: hydrus-rs doesn't save list column widths.
- "force database commit" checkpoints SQLite's write-ahead log (hydrus-rs
  commits each write as it happens); "flush log" writes its line to
  standard error.
- Subscription report mode makes one report, the live reference's
  `IsSyncDue` line, and makes it when hydrus-rs works out a subscription's
  next work time rather than as the reference syncs; the reference's other
  subscription reports are not ported (#184).
- Report modes are offered only where something in hydrus-rs can report:
  blurhash, cache, daemon, db, file, file import, gui, idle, network (and
  silent), shortcut, similar files metadata generation, subprocess and
  subscription. Missing: callto, canvas tile borders, file sort,
  graphics view thumbnail update, hover window, media load, mpv, potential
  duplicates, pubsub and shutdown report modes, and "fake petition mode"
  (there is nothing in hydrus-rs for them to report on or change, or the
  place that would report isn't built).
- The reports use the reference's wording where hydrus-rs does the same
  step (the owner decided on 2026-10-14 that they are hydrus-rs-shaped: the
  wording at the places hydrus-rs has the event, not Python's or Qt's
  shapes). What differs from the reference's text:
  - Python reprs are shaped as Rust shapes the same values: a file's
    hash is hex and its type is named ("png") where the reference prints a
    bytes literal and the type's number; the file info is a tuple of the same
    fields with `false` and `None`; a list of perceptual hashes has no quotes;
    a service is its name where the reference prints its Python object; the
    main window is "main window" and the viewer "media viewer" where the
    reference prints the object's repr; stdout and stderr are in double
    quotes.
  - Subprocess report mode says `KWargs are: args=[...], hide_terminal=...`,
    not Python's keyword dict; the environment and what came back on stdout
    and stderr are the reference's. Only the external programs, the external
    call test and ffmpeg run are reported; hydrus-rs keeps no `RunSubprocess`.
  - The reference's daemon report is the line of its `CallToThread` pool
    ("CallToThread doing a job.") because its daemons run on that pool;
    hydrus-rs reports the two maintenance daemons by their own names
    ("maintain_trash doing a job."), each time they come due.
  - Cache report mode names the cache "thumbnail" or "image" and its key is
    the file's id, not a hash.
  - File import report mode puts "mime" and "file info" at the media
    analysis, which reads them there, so a decompression bomb test is
    reported before them, not after "mime"; "generating thumbnail" and
    "generating perceptual_hashes" narrate work the analysis does from one
    decode of the file. A thumbnail's size in the "Adding thumbnail" line is
    the size hydrus-rs's encoder gives it. The phash median is a float whose
    last digits come from the arithmetic.
  - File report mode has no `Changing file ext`, `Adding file from string`,
    `File path test` or `Thumbnail path test` reports (there is no such step
    in hydrus-rs), no Python stack trace after "Deleting" and "Recycling",
    and the thumbnail path request names only the hash (hydrus-rs's
    thumbnail path does not depend on the type). The "wrong size", "file
    maintenance" and "Deleting"/"Recycling" lines are ported from the
    reference's source, not recorded.
  - Gui report mode reports key events and the manage tags panel opening
    (without the tag repositories, which hydrus-rs does not list there). The
    reference's mouse event reports and its list boxes' "Setting a virtual
    size" lines (Qt layout) are not reported; mouse events are not recorded.
  - Shortcut report mode has the reference's reports for keys passing
    through the main window and the media viewer, a set's command, and the
    command being processed. The reference's reports for a mouse press, for
    a double-click that is tried again as a single click, for a key Qt
    reports as not allowed, and for the sets the main window's children add
    (its thumbnails' and media's) are not recorded. A key the window cannot
    catch is reported as one it is not in a state to catch.
  - Network report mode has the job, header and redirect reports and the
    error as three lines; hydrus-rs sends its own set of default headers,
    so the list the domain manager "sets" and the headers on the wire are
    not the reference's. The reference's report of a URL class lookup
    (`GetURLToFetchAndParser`) has no counterpart.
  - Blurhash mode draws the grid's thumbnails from their blurhash (the
    reference's `_GetThumbnailHydrusBitmap`); the reference's second site,
    its unsized thumbnail numpy image, which the mode makes return nothing,
    has no counterpart.
  - The autocomplete delay holds the one search hydrus-rs makes. The
    reference makes an exact-match search first (not delayed), a delayed
    wildcard search, and a delayed lookup of media predicates, and the delay
    ends early when the search is cancelled; hydrus-rs has no exact-match
    stage, no media predicates lookup, and no cancelling.
    The delay also holds the calling thread, which is the window's: the
    reference delays its database thread, so its interface stays responsive
    while the search waits and hydrus-rs's does not.
  - Silent network report mode prints to standard error, as "flush log"
    does, not to a client log file; under `hydrus serve` that may go
    nowhere that is kept.
- "use faulthandler to log crashes" logs Rust panics (with a backtrace),
  not Python's fatal-signal tracebacks; a segfault inside a native library
  isn't logged.
- Not offered: "thumbnail debug mode" (it lightens alternate canvas pages of Qt's
  thumbnail painting); the mpv "allow crashy files" modes (they switch
  Python mpv wrapper crash handling); "simulate a wake from sleep" (the GUI
  keeps no shared network engine to wake); run fast/slow memory
  maintenance (the caches here maintain themselves on every receive and
  refresh); "force a main gui layout now", "refresh pages menu in five
  seconds", "reload current qss stylesheet", "reload icon cache",
  "isolate existing mpv widgets", "make a parentless text ctrl dialog" and
  "macos anti-flicker test" (Qt widget, stylesheet, mpv widget or macOS
  internals); "review threads" and "show scheduled jobs" (Python threads
  and scheduler); the pympler memory-use entries; profile mode (threads) (there
  is no thread pool of background tasks to time); and the tests, do not
  touch: the ui, client api, server and
  visual duplicates test suites (they drive the Python test harness),
  and both self-sigterms ("induce a program crash" is offered: see Crash log).
- "publish some sub files in five seconds" publishes its five random hashes
  to the "example sub files" page as the reference does
  (`oracle/fixtures/debug_sub_files.json`), but once the page exists the
  reference shows the hashes it does not have as files (phantom thumbnails:
  its `AddMediaResults` makes media of unknown hashes), and hydrus-rs pages
  show only files in the store. The page's `system:hash` takes every hash in
  both. A Help > debug action is hydrus-rs-shaped (DECISIONS.md 2026-10-14,
  the report modes), so the phantom thumbnails are not copied.
- "what is this object?" takes drops anywhere on its window (the reference
  drops on the picture only). A bitmap on the clipboard is read as the
  reference reads it (the first channel of its pixels, then the payload) but
  no recorded case exercises it. The tests exercise drops through the
  window's own `drop_paths` rather than a real winit drop event (a window
  shown by the test platform gets none). A file that cannot be read says
  Python's wording for "no such file" and "permission denied" only; other
  I/O errors use Rust's. Errors about JSON that is not a serialised object
  are worded as Python words them for the cases recorded (bad JSON, a
  non-tuple, an unknown type, a future version); other malformed objects
  give Rust's description of what is wrong. The paste button is a text
  button (the reference's is an icon with a tooltip).
- Profile modes log each slow job's summary and how long it took, where the
  reference follows the summary with Python's cProfile table of the calls
  inside it (there is nothing like it for Rust). The job names are Rust's:
  db jobs are named by the closure that ran (`hydrus_gui::foo::{{closure}}`),
  not the reference's `read nums_pending`; "profile mode (ui)" times menu
  commands only, not the reference's other Qt events (call-afters, pubsub
  and timers); "profile mode (client api)" times a request from its arrival
  to its response, not just the handler's thread. The slow-and-fast count
  in the message is of the client's own jobs; the daemon times its own and
  writes to the same log, but its count is not added.
- Profile and query planner modes count jobs, and plan queries, per database
  directory: one client has one database, but a process here can hold
  several, and a job belongs to its own. The profile lock that makes a
  second concurrent job `EXCLUSIVE` is per database too.
- A debug switch the client set before the daemon first looked is ignored
  (it may be left from a client that crashed); only what is set after is
  followed. The query planner and db report hooks on SQLite connections are
  registered only while one of those two modes is on.
- With no downloader (so no subscription manager) the daemon answers
  "subscription manager snapshot" with a line saying so.
- "db report mode" reports a job after it has run, not before, and leaves
  out the jobs that only read or write the popups (reporting those would
  make a popup of every popup). The client has timers that read the
  database every moment, so the mode is spammier here than in the
  reference.
- Query planner mode plans each statement SQLite runs (as the trace
  callback reports it), once per distinct text, after the job that ran it;
  the reference plans the queries its own `_Execute` is given. The plans are
  SQLite's own, of a different schema.
- The debug switches follow the client into the daemon through the store, a
  second behind; the reference is one process. A report the daemon makes
  arrives as a popup in the client.
- "subscription manager snapshot" is answered by the daemon (it has the
  subscriptions manager), a second after the click. The manager here keeps
  no list of "next work times"; the snapshot works each subscription's out
  when asked, so a subscription that has just finished is not held back for
  two minutes in the snapshot as it is in the reference's.

## Thumbnail open menu

- "focused file in web browser" sends the browser a file URL with the path
  percent-escaped (`file:///home/me/a%20b.jpg`); the reference sends
  `'file:///' + path` unescaped, which on Linux is four slashes
  (`oracle/record_open_menu_actions.py`).
- "similar files in a new page > custom" asks its distance in the shared
  "edit value" dialog (a spin box, titled `choose distance`), where the
  reference's is its own `DialogEdit`; the range, start value and step are
  the same, the look is Slint's.

## Archive/delete filter playback

- The pause command on a file mpv plays (audio, video) is not compared with
  the reference: its recorded mpv widget stayed paused throughout in the
  offscreen recorder, so the recording has nothing to compare. The animations
  (ugoira, animated WebP), which the client's own player shows, are.

## Pages not yet shown

- The reference loads every page of a session in the background and its tab
  reads `initialising (N)` until that page has loaded; hydrus-rs opens a page
  when it is first shown and its tab always carries the name and the count
  the session kept (`oracle/record_tab_selection.py`, `lazy`).

## Thumbnail manage > file relationships

- "set a relationship with custom metadata merge options" and "set selected
  collections as groups of alternates" aren't offered yet. The viewer's
  menu doesn't have the submenu yet.
- The questions the reference asks before each action are asked in its
  words (`oracle/record_file_relationship_actions.py`, from the real menu).
  Clearing false positives says "N false positive relationships cleared."
  (or "No false positives to clear!") in a popup, as recorded. Not ported:
  the yes and no buttons' own labels in its warning for a hundred pairs or
  more of alternates ("they are all alternates" / "some may be
  duplicates"), and its separate warning for that many false positives
  (hydrus-rs sets false positives only in the duplicate filter).
- A group's "best quality file" is offered when the group has other files in
  the page's domain; the reference counts its members per domain the same
  way, but hydrus-rs doesn't distinguish a king outside the domain.

## Database > backup

- A backup holds hydrus-rs's one database file and the media directory
  (`client_files` there), not the reference's four .db files. The backup
  works with the database live (SQLite's online backup) rather than closing
  it, and shows its progress in the modal dialog the reference does
  (published modal, so it opens its dialog unless it finishes first).
- "Simple" means the media is in one location, which may be outside the
  database directory (an imported client's); the reference requires its
  default `client_files`.
- The backup submenu (which entries show, the "(did one recently)" and
  "(last N ago)" label, the multiple-locations note) is replayed against the
  reference's real menu updater (`oracle/record_backup_menu.py`). "No backup
  path is set!" can't be reached from the menu in either client (the update
  entry is hidden until a path is set), so it is not replayed.
  Choosing "restore from a database backup" asks the reference's questions and
  exits the client for a restart at once, with no second question and no
  shutdown jobs; the restart is driven with a stand-in program and the start it
  stands for (`client_store::open_store`) restores the backup
  (`tests/gui/database_backup_menu.rs`).

- Restoring refuses the store's own directory, including aliases. Startup takes
  the GUI lock before restoring or opening the database, and restore refuses an
  active serving process. It stages the database copy before changing the old
  database or SQLite sidecars, and removes the restart request only after a
  successful restore. Failed source copies preserve the old database and media.
  Media mirroring and the final database/sidecar replacement are not one atomic
  transaction: a later mirror/install failure or process crash can require
  manual recovery. A retained request can be retried after fixing its source or
  stopping the serving process, or cancelled by removing
  `restore_from_backup.txt` while the client is closed.

## Database > locations

- "manage granularity" runs its progress in an ordinary popup rather than
  a modal dialog, and its questions in button windows.
- The prefix folder moved first is the first in order, not a random one.
- The offline-folder granularity jobs' cancel and error messages are recorded
  and replayed (`oracle/record_granularity_panel.py`); the cancel is pressed
  on the job's popup after its first status, where the recording cancels the
  reference's job just before it starts (neither has moved a file). The
  client migration's own cancel and error messages are not recorded.
- The offline-folder granularity job can be paused from its popup, as the
  reference's (`JobStatus(pausable=True)`); pausing it is not recorded or
  tested.
- The list selects one location; it sorts by location only.
- The rebalance runs from a non-modal popup (the reference's progress is a
  modal dialog), closes the panel once it has started and opens it again when
  it is done, as the reference does. Its stop is looked at before each move
  (the reference's job looks at most once a second). The custom run time is
  asked in minutes ("set time to run (minutes)"), not hours and minutes.
- Removing the last weighted location: the reference warns that it cannot be
  emptied and then asks to remove it anyway (the warning has no `return`);
  hydrus-rs stops at the warning.
- After a removal the reference's list keeps a row selected (Qt moves the
  selection on); the native list selects none.
- A thumbnail location that is cleared, and holds no folders, is not listed
  any more, and "move files now" is not on offer while a location it would
  move to is missing, as in the reference (`oracle/record_locations_panel.py`).

## Database > file maintenance > clear orphan files

- Moving: the reference moves each orphan as it finds it during the scan;
  hydrus-rs scans, then moves, saying "moving orphan files: 1/1". The result
  and the last line are the same. Deleting waits as the reference does (two
  seconds after the scan, five before each kind) so it can be cancelled, and a
  cancelled job leaves its popup as it was (`oracle/record_clear_orphans.py`).


## Validation pass: backup and migration failures

Cancelled backups report an incomplete operation and do not advance the last
successful backup time. Cancellation is checked between media files; the current
SQLite backup or file copy finishes before cancellation can be observed.
Unlike the reference's unconditional completion text, cancellation is not presented
as a successful backup.

Client granularity migration records the destination chosen by the physical mover,
including prefixes merged from different storage locations. An in-memory move
journal restores exact original paths on cancellation, move failure or database
publication failure; existing destination files are never overwritten. A process
crash or failure during rollback still requires manual recovery from a backup.

Failed duplicate auto-resolution approvals/denials reload actual pending pairs
and display the error, preserving unprocessed pairs after a partially committed
batch. The delayed popup remains a bounded implementation: it is checked between
chunks and cannot appear while the first long-running chunk is in progress.

## Validation pass: pending dialog ownership

Database maintenance questions and service choices now belong to their Main
binding. No, Cancel, native close, hidden input, rebind, accepted client exit and
final Bound release retire pending admission; retained callbacks cannot write or
displace another dialog. An already admitted worker may finish after its window
closes. Vacuum additionally requires a currently pending confirmation and eligible
selection, and accepts it only once. These repairs do not establish complete
reference parity for every maintenance command.

The shutdown maintenance question treats Cancel/native close as abandoning exit;
No and timed auto-no register skipped work and continue. Password dialogs accept
text only at a text step and Yes only at the current clear confirmation. Retired
password dialogs cannot change the lock. Network-error close callbacks hide only
their own window, preserving a replacement error.

Validation repairs now invalidate cached thumbnail colours when the stylesheet
changes and hide an exact retired colour picker on repeated Cancel. Wheel
controls publish their initial measured geometry as well as later changes.
These repairs passed full Linux replay at `56b93ae49` (696 GUI tests).
Completion credit remains limited to the 94 independently reviewed original
leaves banked across seven checkpoints, with the latest
334-item checkpoint (checkpoint `63f9e35ab`, in git history before 2026-10-08);
other repaired behavior retains its scoped assessment.

Speed and Memory helper overlap and favourites capture setup are repaired and
validated at `7c3c1aac5`; the preceding failed run is retained in the checkpoint.
All 697 GUI tests pass with existing assertions intact. The 18 new approvals are
finite: watcher timing controls are below the saved Options viewport, some
consumer captures lack matching Qt UI images, and neither headless images nor
injected clocks establish physical-display or wall-clock parity. The separate
thumbnail Debug clear-action evidence gap, colour-picker clipping, thumbnail
preview-checkbox input/enabled behavior and idle Options clipping remain pending.
Six earlier sidebar/tab descriptions are corrected without changing their
counts or assessments; original archived reviews remain unchanged.

Colour-picker geometry and thumbnail preview-checkbox behavior are validated
at `9bec37964`. The layout retains the native RGB-only picker
scope; it does not add Qt HSV/HTML/history features. Actual checkbox/dropdown input, displayed-state checks and
disabled-state observations preserve the existing staging, cancellation and
consumer assertions. Full Linux validation and fresh independent render review
approve these seven scoped leaves, bringing the ledger to 326 with 49 candidates
pending. The preceding paragraph records the earlier checkpoint; picker and
checkbox blockers are now resolved. Idle clipping and clear-action evidence
remain in the next bounded batch.

The idle layout repair preserves complete ignore captions and their existing
None/enabled interlocks. Its two-line presentation differs from Qt's horizontal
Noneable control. Only browsing/API threshold candidates are under validation;
mouse movement is still observed in application windows rather than globally.
Full Linux replay and fresh independent review at `c768fef48` approve only the
two selected thresholds. Constructor-state observations do not claim physical
checkbox input, and the unrelated CPU ignore caption remains clipped.

The preview and thumbnail-clear evidence additions do not change product
behavior. Preview captures show freshly bound default/saved Options states;
controlled interval timing, cap-before-minimum and cancellation checks remain.
The clear-menu and reloaded-thumbnail captures supplement cache-state assertions;
images alone do not establish access-history reset, generation or memory parity.
Qt/native storage accounting and preview-acceptance differences remain scoped.

Full Linux execution and fresh independent review at `c768fef48` approve the
two preview controls and clear-thumbnail-cache action alongside the two idle
thresholds: 331 signed off, 91 new across six October 6 checkpoints, 44 pending.
The earlier compile-only E0373 failure is retained; the repaired run passes all
698 GUI and 67 media tests. No matching Qt Options/menu images or full-pixel
parity are claimed. Prior checkpoint paragraphs remain historical records.

The duplicate-colour repair uses Qt Canvas's default black status text
instead of pale grey on the default white background. Saved role 11 still
overrides that fallback; it does not introduce automatic contrast selection or
arbitrary QSS parity. Existing A/B colour calculations, transparency samples,
staging and ownership assertions remain intact. The three existing colour
candidates passed full Linux execution and fresh independent review at
`63f9e35ab`: 334 signed off, 94 new across seven October 6 checkpoints, 41
pending. The two supplemental override images contain live opaque media and
later comparison results; they prove status colour, while the eight controlled
probe images retain background/clipping evidence. No broad pixel or palette
parity is claimed.

The presentation/appearance evidence batch changes test captures only.
Native tab/sidebar geometry remains distinct from Qt; hidden sidebar and ClearAll
states have source/JSON evidence rather than matching Qt screenshots. ClearAll
still advises restarting the client to see changed counters. Blurhash captures
use the real missing-source worker and finish the owned paint clock with saved
fade enabled; they do not establish whole-cell Qt blending parity. Background
captures compare the recorded 31x17 marker's extent/anchor and clear policy, not
whole-window pixels. Fade, renderer architecture and broader structural parents
remain outside the five selected leaves. Full Linux validation and fresh independent
review at `05000f10e` approve exactly these five scoped leaves: 339 signed off,
99 new across eight October 6 checkpoints, 36 pending. The 19 inspected captures
and 699 passing GUI tests preserve these limitations; no broader renderer/fade,
parent, alias or deferred-platform completion is claimed.

The validated suggested-tags width/layout captures grant no recent, related, lookup
or parent credit. Opening preferences remain owner-local; persisted most-used
broadcasts retain the existing 200ms observer. Native frames differ from the Qt
post-activation frame, its inline editing and Clear action. Current fixture CJK
glyph rendering differs while Unicode row/draft data remains asserted. The saved
width property is not a direct measured-geometry observation. Fresh review at
`e886e68ed` verifies readable list boundaries and layout; CJK glyph rendering
remains different from Qt. Exactly these two leaves are published, bringing
the total to 341 signed off with 34 existing candidates pending.

The validated namespace Add/Delete repair distinguishes the real entry widget's
empty-text veto from the existing handler-level fixture, which substitutes
Quick.EnterText. The new reference recorder drives actual Apply/Return and
warning acknowledgement. Its parent panel is shown standalone, mixed Delete
selection uses the list's real selection helper, and random RGB values are not
fixed expected colours. Native title metadata is asserted separately because
headless snapshots omit native title-bar decoration. No Namespace Edit, parent,
alias or deferred-platform completion is claimed. Full Linux validation and
independent review at `4b5e7ae15` approve exactly Add/Delete: 343 signed off,
32 existing candidates pending. Native dialogs differ in footer proportions,
font metrics and warning icons; automatic OS focus/modality and destruction
closure for every shown child are not established. Continued typing explicitly
clicks the retained LineEdit after acknowledgement.

The preview window's corner, the ratings examples and the duplicates hover are
compared by sizes and the rules that place them, not by pixel positions: the
reference's hover is Qt widgets with their own fonts, margins and spacing (its
rows are two pixels further apart than ours, its location text another font),
where ours is drawn by Slint. The duplicates hover holds more than the
reference's (the decision buttons are text), so it is wider and taller than
the reference's at the same window size; its place and the rule for its width
are the reference's. The reference's slideshow menu raises an error for a
duration of infinity (`inf` or `1e400`); ours shows it.

Manual export remakes the names as soon as rows are removed. The reference
renumbers the rows but keeps showing (and would export to) the names made
before the removal until the phrase or destination changes, a stale cache, so
`oracle/fixtures/export_names.json` is matched by number at once and by name
after the phrase is entered again (as "file metadata reflects the database"
above).

The export folder editor says why a typed search can't be parsed, under the
query; the reference's autocomplete leaves the text in place and says nothing.

Manual export's browse button asks for a folder without the reference's
starting folder (the destination typed so far); the picked path and the rows
after it are the recording's, the picker's start is not. Its removal of rows
remakes names at once; the test compares names after the reference's refresh
(its stale names, which a later export would use, are not reproduced or tested).
The recordings' phrases include `../` and absolute ones: rows that leave the
destination read "INVALID, above destination directory" as the reference's do.

Manual export's "open location" reports a missing destination in the window's
status line ("That location does not seem to exist!") where the reference shows a
critical dialog; File > open > installation directory opens the Rust executable's
directory.

## Options > thumbnails

The grid's geometry under the thumbnail size, border and margin is replayed
against the reference (`oracle/record_thumbnail_grid.py`): spans, columns, the
grid's content height, click hits and the size each thumbnail is shown at.
The border's drawn width on each edge of a thumbnail is compared with the
reference's own painted thumbnail (`oracle/record_thumbnail_border.py`),
measured on the rendered pixels; its colour is the theme's, not compared. A
selected thumbnail at a border of 0 or 1 px is drawn 2 px wide here, where the
reference draws 0 or 1; selected thumbnails are compared only from 2 px.
Click hits were
recorded for the first two columns and rows only, at one viewport per setting,
and thumbnail positions are the layout's rule rather than read from the
rendered grid.

## Options > media playback

The `mpv.conf` copy replaces a read-only mpv.conf; recorded as root the reference did too, but run as another user on Linux its mirror keeps the old file (it makes the destination writable only on Windows).

## Import options > external programs

The import options editor's external programs page is the reference's
(`record_import_external_programs.py`, `import_external_programs.json`): a list
of "call NAME on WHEN" entries with add, edit (each selected row in turn,
stopping at a cancel) and delete (after "Remove N selected?"), the entry editor
with the registered "send single file" calls by name and the four "when"
choices, and its notices (no calls; a call that is not registered).

Imports run the programs for a new file or one already in the client, in the
order added, with the file's path, URI and hash; a program that cannot be run,
times out, returns non-zero, is of the wrong kind or is not registered pauses
subscriptions, import folders and file queues, as the reference does, and says
why in the log. A call using the file id fails and pauses them too, as in the
reference, whose string processing refuses that number (`TypeError`). A file
the client already has that a downloader does not fetch again runs the
programs too.

Differences:

- The entry editor is a small window with its own apply and cancel.
- The reference shows a failure's message as a popup and prints its whole
  environment; here it is in the log only.
- The reference runs the programs after the whole import of a file, tags and
  notes included, and only for file seeds. Here they run in the importer's
  `import_file`, as soon as the file is stored, so every way into the importer
  runs them (the Client API, drag and drop), not only file seeds.
- The "wrong kind" and "only failing entry" cases are from the reference's
  source, not recordings.
- The registered calls' OS default launch (`xdg-open` and its kin) is not
  tested: a test cannot open a program on the machine.

## Options > external programs

- The job list has "send single file" and "send single URL" only; the
  reference's "send multiple files" job (parameters file paths / file URIs) is
  not ported.
- The timeout is one seconds box (1 to 3,599) with the "this can live for a
  very long time" checkbox; the reference uses a minutes-and-seconds widget
  (minutes stop at 59, so it also stops at 59:59). A stored timeout of an hour
  or more opens as the reference's widget shows it: its minutes held at 59 and
  its seconds kept (3,600 shows as 3,540)
  (`oracle/fixtures/external_call_editor.json`).
- The reference's tooltips on the warning, timeout, hide terminal and text
  controls are not shown (Slint 1.18 has a `Tooltip` element, as the tag filter
  and preview controls now use; these have not been wired).
- The help menu button is a "help ▾" button with one entry, not the help icon.

- The CPU-busy check reads per-core times from `/proc/stat`, so it exists on
  Linux only; elsewhere the system never reads busy. The reference's
  just-woke-from-sleep condition is not part of the idle gate here.
- While idle mode is forced, hydrus-rs clears the CPU-busy state. The
  reference's `SystemBusy` just returns false and keeps its last stored value,
  so when forcing ends the old busy value comes back until the next look (up to
  a minute later); here it does not.
- **Trash maintenance order.** When the trash is over its maximum size,
  hydrus-rs deletes the oldest-trashed files first. The reference asks its
  database for the oldest 256 "oldest first" (its comment says so), but turns
  them into a set of file ids before deleting, so it deletes as many files,
  eight at a time, in roughly file-id (import) order instead
  (`oracle/fixtures/trash_maintenance.json`, the two ordering scenarios). Which
  files go differs; how many, and the size and age boundaries, are the same.

## Quick-leaf checks (notes)

- **Media Viewer playback** (still/animation/audio/video and scanbar) is left
  untagged: the animation and scanbar tests run everywhere, but the libmpv
  video test is skipped where libmpv is not installed (CI installs none), and
  no test plays audio in the viewer.
- **Import local files directly from source** now works: with the option off a
  local import reads the file where it is; with it on (the default) it is
  copied to a temporary path first, as the reference does. The reference's
  "copying file to temp location" status text is not shown. The copy goes in
  the database folder's `tmp` (on the same disk as the database, removed after
  the import), not the system temp directory the reference uses, so it does not
  move files off slow source storage onto the system partition. Only local
  imports and import folders read the option; the Client API's add file by path
  and the other import paths always copy, as the reference's do.
- **Approve/deny progress** has no cancel, as in the reference. Its popup
  appears once four seconds have passed at the start of a chunk of four pairs;
  the reference publishes it after four seconds regardless.
- **Shutdown and CPU options** live-enable their dependent rows only after the
  options are applied and reopened (the reference enables them as the control
  changes).

## System tray

- **Minimise to tray is unproven against a real window system, and Wayland
  cannot do it.** Winit has no minimise event, so the main window is looked at
  four times a second (only while the option and a tray are there) and hidden
  to the tray when it is found minimised. Winit answers `is_minimized` on X11,
  Windows and macOS; on **Wayland it does not** (`None`), so there minimising
  just minimises, whatever the option says, while closing, starting hidden,
  the icon's click and File > minimise to system tray work. The test of that
  leaf drives the real tray controller and Slint's own minimised state in the
  headless platform, never winit's `is_minimized`, and nothing has been run
  against a real X11 window manager; the leaf is tagged on the controller's
  behaviour (the option read, the window hidden to the icon, restored on show,
  nothing hidden with no tray), with the platform limits above. The reference's two "BUGFIX"
  switches (minimise-hide using event-deferred state-prep, with post-show
  state restoration) work around Qt's own window state events and have no
  counterpart; the window is restored from the minimise before it is hidden,
  which is the reference's default path.
- **The window goes a third of a second after the icon appears.** Slint's
  event loop ends when its last visible window or tray icon goes, and a tray
  icon only holds the loop a turn after it is made, so hiding to the tray
  shows the icon first, hides the window 300 ms later, and does not hide it
  at all if the icon could not be made. This has been checked only as an
  order of events against a recording tray; no real tray host (the container
  has no session bus) has been seen to keep the loop alive.
- **Whether there is a tray** is looked for on a thread of its own (a
  StatusNotifierWatcher on the session bus), at the first need, waited for at
  most half a second, and again every five seconds. A tray that appears later
  is noticed within that; one that goes away while the client is hidden to it
  brings the window back within a quarter of a second of the next look.
- **Only the main window is hidden.** The reference hides every top-level
  window (and, when a dialog is open, brings the dialog forward instead of
  hiding). hydrus-rs's other windows are separate Slint windows with no list
  to hide them from, so they stay where they are.
- **The icon's exit entry shows the window first**, so that the exit
  confirmation and shutdown work have a window to run in; the reference asks
  with the main window still hidden.
- **The icon is Slint's**: a StatusNotifierItem, so its look, and whether a
  left click or a menu is offered, follow the desktop's tray host. The
  reference's middle click (flip show/hide) is not delivered by Slint; the
  menu's first entry does it. The icon is `static/hydrus_non-transparent.png`,
  the reference's. Menu checks are Slint's `checked`, kept by the client (the
  reference regenerates its menu).
- **"Is there a tray?"** is whether a StatusNotifierWatcher is on the session
  bus (see above). A watcher that does not
  actually show icons still counts as a tray.
- The tray menu's entries are checked against the recording for their words
  only (the headless platform has no menu to open), and Slint cannot show the
  reference's tooltips on them.

## Manage tags: cog, removal, viewer dialog (issue 86)

- The cog lacks the reference's moderator item ("modify users who added the
  selected tags"): it exists only for tag repositories, which are out of scope.
  Its menu is the shared native popup, the same one the write autocomplete uses.
- The cog, copy and incremental buttons are text ("⚙", "copy", "±") rather than icons;
  "Copied 3 tags!" is a line of text under the buttons, not a micro-notification on
  the copy button.
- "What would you like to do?" is the shared native question overlay with the two
  choices as its buttons (the reference's local services never offer more); the
  per-choice tooltips are computed (and tested) but not yet shown (Slint 1.18's
  `Tooltip` could carry them).
- The tag list's menu (`oracle/record_manage_tags_list.py`) has no "tag display"
  switch in advanced mode: the reference's offers to show the list's display
  tags instead of the stored ones, which the dialog's list does not draw. The
  list also lacks what the selection tags box lacks: dragging over tags to
  select a run, scrolling a key-moved tag into view, and the keyboard going
  back to the list when its menu closes.
- **Tags with the same ideal sort by their own text.** Sorted with siblings
  (the default), `kitty → cat` and `cat` tie; the reference keeps them in the
  order they joined the list (the files' existing tags first, then those just
  entered), hydrus-rs puts the one whose own text sorts first first. A tag's
  parent rows under it follow the reference's set, so their order varies from
  run to run there; the manage tags flow compares them sorted.
- The viewer's Manage tags is its own window, not a frame belonging to the viewer;
  it is closed when its own "close" is pressed rather than with the viewer. If a
  Manage tags window opened from a page is already open, F3 in the viewer shows that
  one (which does not follow the viewer).
- **File lookup scripts are out of scope** (owner decision 2026-10-09: a legacy
  feature superseded by downloaders). Not ported: the suggested-tags
  file-lookup panel (and its tab), the script editor and manager, the favourite
  file lookup script option, and `show_file_lookup_script_tags`, which stays an
  Options row nothing reads. The default notebook page "file_lookup_scripts"
  falls back to the first available page, as the reference does with the panel
  disabled. They are the leaf `file-lookup-scripts` (out of scope).
- Suggested tags: the related panel has the quick, medium and thorough buttons
  and searches from the selected tags (see "The related panel" below for how
  the time budget differs). Adding a tag does not search again, as the
  reference's does not; the listed suggestions are filtered again.
  `audit-media-tags-missing-suggestions` is tagged on the panels' replay
  (`suggested_tag_panels.rs`); `audit-options-nested-tag-suggestions-tabs` on
  `suggestion_options_consumers.rs`, which sets the durations, the concurrence
  threshold and the recent count through their Options rows and replays what
  the reference's buttons then ask for (the time each gives) and list, and
  what the recent panel shows. A concurrence threshold of 100% crashes the
  reference's related search (a math domain error); hydrus-rs lists nothing. The
  recent-tags-in-quick-entry-dialogs count is read by the interactive tag
  shortcut's quick dialog (`shortcut-interactive-tag-entry`,
  `interactive_tag_entry.rs`).
- Interactive shortcut commands take local tag services only: the reference
  also offers its numerical and inc/dec rating services, asking for a number
  of stars or a count; hydrus-rs's editor does not list them. The thumbnails
  run the "media" set's tag and rating shortcuts (interactive or not) on the
  selected files, but not a custom set's, and none of the media set's simple
  commands. The quick dialog is a window of its own, not modal: the viewer or
  page behind it keeps working while it asks, but pressing the shortcut again
  only brings the open dialog forward.
- The write-autocomplete leaves (`audit-media-tags-autocomplete`,
  `siblings-autocomplete`, `parents-autocomplete`) are tagged on the tests in
  `write_autocomplete_leaves.rs` (rows, entry, context menu, paste and manual
  fetch against the recording); the rest of their long notes (selection,
  keyboard, undo history, pointer drags) have tests of their own and were
  not re-verified here.

- **Out-of-range numbers in the services editor.** The Client API port, a numerical rating's star count and its icon padding refuse out-of-range values with an error on Apply; the reference's spin boxes clamp them as they are typed.

## Preview sound

- The preview plays through the media viewer's player (`mpv.rs`), so it needs
  libmpv; without it the preview keeps showing the still, as the viewer does.
  The tests run without libmpv: the preview's player records what it was asked
  to play and the volume and mute it was given, and the tests check those
  (which kinds play, which volume applies under each setting, the control, the
  Options row). **Only verified with libmpv, by hand and not in CI:** that
  sound actually comes out, that video frames replace the still in the pane,
  and that a file starting paused (`preview_start_paused`) is paused (the
  decision is made, but nothing observes the pause without mpv).
- The collect control's button does not light up under the pointer or when
  pressed: a touch area laid over it takes the clicks (so that a middle
  click can clear collecting, which a std button does not report), and the
  button only draws whether its choices are open.
- The embed button (a kind set to "start with embed button", in the media
  viewer or the preview) is drawn as the reference draws it, but the area
  around the thumbnail is the canvas's own background rather than the
  button's painted background colour. In the media viewer the pointer over it
  is the viewer's arrow, not the reference's pointing hand, as the viewer's
  own pointer area takes the press (so that its other buttons do there what
  they do anywhere on the canvas).
- The reference's preview control is a pop-up window that appears when the
  pointer is on the global mute button; here it is drawn in the pane, at the
  bottom right of the media, and opens in the same way. Its look (icons are
  text speaker glyphs) is not the reference's.
- The preview's player is one per window, not one per page: switching pages
  starts the new page's file afresh, rather than keeping each page's player.
- The preview starts playing only once its still has decoded and been accepted,
  so a file whose still cannot be decoded is not played; the reference sends
  the file to mpv whatever its thumbnail or still does.
- The preview's right-click volume menu (`AddAudioVolumeMenu`: global, preview
  and per-player mute) is not ported. The control's two mute buttons show the
  reference's tooltips ("Global mute/unmute", "Mute/unmute: preview viewer",
  recorded in `oracle/fixtures/tag_filter_tooltips.json`) after the pointer rests
  on them for half a second (Slint's `Tooltip`; the popup and its text are tested).
- A change to the preview's show action while a file plays restarts it within
  a quarter of a second, not at once.

## Leaves left untagged because only part is tested

- **mpv "set null audio device on silent media".** The Options row and the player plan's audio device are tested; mpv itself is not driven (no libmpv), and the leaf is out of scope.

## Tooltips, petition reasons and the related panel (issue 86 leftovers)

- **Tooltips** use Slint 1.18's `Tooltip` (a popup after the pointer rests half
  a second), not Qt's; they wrap at Slint's width, not at `WrapToolTip`'s 80
  characters, and use Slint's look. The tag filter controls carrying the
  reference's `TagFilterButton` tooltip (the whole text its label may elide) are
  tag migration's two, the tag display options' two, the string tag filter's, the
  import options' "get tags" and blacklist buttons, and the Client API
  permissions' "edit permitted tags" button (the reference shows a single
  button labelled with the filter; hydrus-rs shows a line of text and a button, so the
  tooltip is on the button). The tag display options' button labels lack the
  reference's "tags shown: " prefix (a pre-existing difference), so their
  tooltip is the label. The editor's "show other panels" button has the
  reference's tooltip. The popup is observed in the tests of "show other panels"
  and the preview's mute buttons (a picture drawn after the pointer rests,
  differing with the text); the other buttons use the same `TipButton` and their
  windows' tests assert the text they hand it.
- **Petition reasons.** The reason question (a tag repository's sibling or parent
  pend or petition) offers the recently typed reasons for that kind and action
  (as many as Options > tag editing > "Number of recent petition reasons to
  remember in dialogs" keeps; 0 remembers none), then the fixed reasons, as buttons
  that answer with them; a typed reason that is not a fixed one is remembered.
  Replayed from `oracle/fixtures/relationship_reasons.json`. A repository
  account's permission handling is not ported: the reference, for an account
  with moderate permission on the content type, skips the question and uses
  "Entered by a janitor."; hydrus-rs always asks. (Tag repositories are
  out of scope: its own leaf, `relationship-reasons-account-handling`, is marked
  out of scope with the PTR.)
- **The related panel** (Manage tags > suggested tags) has the reference's
  quick, medium and thorough buttons, reading Options > tag suggestions' three
  durations, and searches from the selected tags alone (excluding the other tags
  on the files and their parents) when some are selected; the two toggles and the
  buttons carry the reference's tooltips. The status line reads "Searched N tags
  in T." (with "(S skipped)" for tags with no count), or "D/N tags searched
  fully in T." when the time ran out. hydrus-rs scores exactly: the time is checked
  between search tags, and a tag the time ran out before is not searched at all
  (the reference stops partway through a tag and keeps what it had, and samples
  at most a few hundred files per search tag). Results can therefore differ from
  the reference's on large corpora; on the recorded one they match. The
  file-lookup-script panel remains unported, so
  `audit-media-tags-missing-suggestions` and
  `audit-options-nested-tag-suggestions-tabs` stay untagged (the latter also
  lacks the favourite file lookup script choice and the recent-tags count for quick
  entry dialogs, which have no consumers).

## Options and shell leftovers (#91, #92)

- **Help pages.** Help > open help, Help > changelog and the help buttons of
  the external programs and import options panels go through one helper
  (`documentation.rs`), as the reference's `OpenDocumentation`: the page from a
  `help` folder beside the program where it exists (opened as a `file:///` URL,
  with its `#fragment`), otherwise "You do not have a local help! ..." with
  open online help / open how to build guide / forget it (#182). hydrus-rs does
  not ship a help folder, so out of the box it always asks. The reference's
  other help buttons (subscriptions, sidecars, downloader login, ratings,
  GUGs, formulae, URL classes, database migration) have no counterpart:
  those windows have no such button.
- **The startup password window** is hydrus-rs's own window ("hydrus client"),
  not the reference's "Enter Text" dialog over the splash; its blank-entry
  warning ("Cannot enter blank text here!") shows in the window rather than in
  a message box (`oracle/record_text_entry_checks.py`).

- **Undelete with several files.** The reference asks its single-file
  question whatever the number of files (it says "this file"); so does
  hydrus-rs, with the one domain. The remote-repository case of the question
  has no counterpart (no remote file services).
- **Options search (`audit-options-options-search`).** The search offers
  722 of the reference's 738 entries (`oracle/fixtures/options_dialog.json`),
  and 23 more. The index has the reference's help paragraphs (drawn as text
  rows on the pages, in their boxes), the labels inside the compound editors,
  the byte controls' unit, the labels it computes from the machine (the core
  count; how many thumbnails, screens and 720p frames a cache holds; the
  prefetch check) and the service a control shows when it opens, captured when
  the window opens. Entries for widgets hydrus-rs draws elsewhere go to the
  nearest control: the import options page's labels to the import options
  button (the manager is its own window), "help for this panel -->" to the
  external calls row, the most used tags child's "Tag service:" to its button,
  and the reference's second recent-tags count to the recent tags row (it has
  no second control here). The test compares the whole list and pins what is
  left, each with its reason, in
  `oracle/fixtures/options_search_known_differences.json`:
  - Qt's style page (styles and stylesheets) and the Qt media player's device
    chooser;
  - the file lookup scripts (out of scope), and the curl_cffi test control;
  - the current text of the collect control's namespace dropdown ("chapter"),
    which the native collect control does not have;
  - four blank labels of the viewing statistics time controls;
  - **extra** entries: native time controls list days, hours, minutes and
    seconds where the reference's widgets for those controls show fewer units.
  The native window has no collapsible boxes or inner tabs (they are
  flattened into headings), so choosing a result needs no expanding. A
  paragraph of help is a row of its own and is highlighted when chosen. The
  screen-dependent estimates need the screen the window is on, which the
  window system answers only once the window is shown; opened before that
  the screen-size entries are left out.
- **Application display name on every window
  (`audit-options-gui-main-window-application-display-name`).** Qt's Linux
  plugins append the display name to every window title after an em dash
  ("manage options — hydrus client 688"; the main window is titled "main", so
  "main — hydrus client 688"), recorded under Xvfb by
  `oracle/record_window_titles.py` (offscreen Qt composes nothing). hydrus-rs
  titles its windows the same way, with its own version for the reference's,
  and a hyphen (" - ") on Windows, where Qt uses one. Changing the name
  retitles the windows already open (`UpdateAppDisplayName`). A window whose
  own title is empty would show only the name in Qt; every hydrus-rs window
  has a title, so the case does not arise.
- **Status bar activity (`audit-options-status-activity`).** Idle and CPU
  busy have the reference's tooltips. The **application-busy** field uses the
  reference's wording and thresholds ("working" above 3 jobs, "busy" above 8,
  looked at most every ten seconds, tooltip "There were N threads doing jobs
  at last check.") but counts hydrus-rs's own work: the daemon's downloads in
  flight (files and gallery pages, as it last said, if within ten seconds)
  plus the client's running maintenance passes, not Python threads. The **database**
  field says "db reading", "db writing", "db committing" or "db locked" (paused,
  as for a backup) for this window's connection (the daemon is another
  process, so its work is not shown), with the tooltip "current db job: <job>"
  as the reference's (`oracle/fixtures/status_db.json`). The reference names a
  job by its database action ("write import_file"); hydrus-rs's jobs are
  closures, so a job is named by the function it is written in ("write
  set_statuses"), hydrus-rs's own names. Several reads can
  run at once here; the tooltip names the writer's job, else the latest read's.
- **`audit-options-importing-drag-and-drop-when-dnding-a-url-onto-the-program-switch-to-the-page-where-it-lands`
  stays untagged.** winit 0.30 delivers `DroppedFile` for dropped files on
  X11 only, and its X11 drop parser rejects every non-`file://` URI
  (`UnexpectedProtocol`), so a URL dragged from a browser never reaches the
  program; on Wayland winit has no drag-and-drop at all. With no URL drops
  there is nothing for the switch-to-page option to act on. It would need a
  platform drop handler outside winit.
- **`audit-options-geometry` stays untagged**, as documented under Frame
  locations: main window saves, and the opening rescue, are proved; other
  frames' saving and the reference's minimum size are not.
- **The mpv "Preferred audio output device" applies as each file loads**
  (the player sets `audio-device` before every load); players already open
  are not updated when Options is applied, though the reference's tooltip
  promises that ("Will update all new existing mpv players immediately on
  dialog ok").

### Command palette: unrecorded cases

The palette's media-menu rows and the effect of activating one are recorded only for a page with no files (`oracle/fixtures/command_palette.json`); rows for selected files are replayed against `palette_media_rows.json` (below). Favourite searches opened from the palette are compared for page count, synchronisation, sort, collect and (with the option off) the shown page's unchanged name. The palette lists the reference's whole menubar, including actions the menubar hides until a backup location is set ("update database backup", "change database backup location…", which native lists too); native lacks the Help > debug action "review threads" (it shows Python threads and job schedulers), which is out of scope (DECISIONS.md, "Out of scope, signed off": the 79 leaves triaged on 2026-10-08). Which of several children a page-of-pages row shows is not recorded either (the recording has one child).

The palette's media-menu rows for a page with one and with three files selected, for nine queries, and the effect of activating a row on the selection, are replayed against `palette_media_rows.json`; they match the reference's except the two single-file rows "copy bitmap" and "copy thumbnail bitmap" (the bitmap exchange is not ported).

The options search bar's place (above or below the page list) is compared with the reference's laid-out `_options_search` and `_listbook` geometry. Our field is 30 px high, Qt's 23 px, and ours is 6 px from the list, Qt's flush.

The "open files in a new duplicates filter page" command (shortcut command 154) differs from the reference in two ways. In the media viewer the reference then pauses the video (`_MediaFocusWentToExternalProgram`, `ClientGUICanvas.py`); ours leaves it playing. On the thumbnails with nothing selected the reference still opens a page (with no files); ours does nothing, as the key is taken and ignored.

### Downloading misc options: unrecorded cases

The text of a URL class's refusal to match (for example the leading-double-slash case) is not compared with the reference's, only whether a URL matches and what it becomes. The "consider %20 the same as space" option is checked on a gallery's first page only. The pause and stop characters are plain strings and are not recorded.

## Auto-resolution rules panel: regenerate numbers and resync (recheck)

The reference's auto-resolution tab has cog entries "regen numbers" ("This will
delete all the cached pair counts for your rules...") and "resync rules to
location contexts" ("This will check that every rule is tracking all the pairs in
its search domain..."), recorded in `oracle/fixtures/auto_resolution_resets.json`.
hydrus-rs keeps no cached counts to rebuild (it counts from its tables) and its
rules follow their searches' domains as they are edited, so it has no such buttons.

## Auto-resolution review: order of pending pairs

The reference lists a rule's pending pairs in the order its table scans them
(no ORDER BY, so by how the rows were inserted); "only sample this many" takes the
first rows of that scan. hydrus-rs lists them by the pair's group ids, so with
a sample limit the same number of pairs, not the same pairs, are shown
(`oracle/fixtures/auto_resolution_pending.json`, `tests/gui/auto_resolution_pending.rs`).
Approving pairs now drops, from every rule's queue, the pairs that are no longer
potential duplicates (as the reference does as groups merge), so approving
`A-B` and `B-C` leaves no `A-C` waiting.

- **Queuing URLs to a named downloader page** (the force metadata refetch and the
  missing-files redownloader) does not check that a URL's class has a parser,
  as the reference's sidebar `PendURL` does not; only `ClientGUI.ImportURL`
  (drops, the clipboard) does. A URL that cannot be parsed fails when fetched.
- **Archive/delete filter, "forget" answered no:** the reference leaves its
  finish dialog up; hydrus-rs goes back to its question. Not recorded (the
  recorder's forget-no is the dialog staying open).

## Crash log (`hydrus-core::crash_log`)

A deliberate step beyond the reference, so problems on a real collection can
be diagnosed afterwards. The owner chose always-on crash logging (2026-10-14).

- The reference logs crashes only while Help > debug > debug modes > "use
  faulthandler to log crashes" is on (Python's faulthandler writes native
  tracebacks to a `client crash - <date>.log`; it is off at boot). hydrus-rs
  logs every Rust panic always, in the GUI client, `hydrus serve` and the
  other `hydrus` commands, to `client crash.log` (capped, with one rotated
  `client crash.log.old`) in the database directory.
- The menu entry stays, **shown on and unable to be turned off**. Choosing
  it posts a popup saying where the log is. The reference's faulthandler also
  reports native crashes (a segfault in a library); that needs a signal
  handler, which is `unsafe` code this workspace denies, so **a native crash
  (a segfault, an abort from a C library) is not logged**; only panics are.
  If these turn out to matter, the log could grow a child watcher that notes
  a missing clean-exit marker (the session-startup marker already exists).
- What a worker does after a panic is unchanged. The `serve` loops that
  await a blocking job treat the panic as that pass failing and try again
  after `AFTER_ERROR` (similar files, file maintenance, auto-resolution);
  the trash worker logs an error and stops; the desktop client's detached
  threads (popups, previews, exports) end quietly and their results never
  arrive. The log is how to find out that this happened.
- A panic with no database directory (`hydrus --help`) goes to stderr only.

- **Wave 5, group W5-12: what remains** (wound down 2026-10-14; the owner
  stopped the wave to save usage).
  - (W6-3, 2026-10-23: the database field and the highlight's second site are
    done; see the status bar and the subscription gap notice below.)
- **A subscription's gap notice has no button.** When a query hits its
  periodic file limit without meeting a file it had seen, the reference's
  popup offers "start a new downloader for this to fill in the gap!", which
  opens the "subscription gap downloaders" page with the query pended
  (`ClientImportSubscriptions.py:234`). hydrus-rs's subscriptions run in the
  daemon, another process, so its notice is text only; the gap downloader
  itself (and its highlight) is reached from Help > debug's "sub gap
  downloader test" popup, as in the reference.
  - `audit-network-download-control-cog`: the engine tests on branch
    `claude/w5-12-2` check the cog's four actions against the recorded
    `actions.retry` flags (connection wait, server bandwidth wait, domain
    scrub, gallery token). That branch also renames the jobs list's header
    approval and engine-slot waits "waiting for validation" and "waiting for
    free work slot", and sets `audit-network-jobs-waits` to sound. It was
    pushed without being built or run, and has no pull request.
  - `...advanced-search-media-menu`: "copy bitmap" and "copy thumbnail bitmap"
    need the bitmap exchange.

## Options > file viewing statistics, downloading (recheck notes)

- **Viewing statistics tracking** is proved through the media viewer only
  (`options_viewing_tracking.rs`); the preview and duplicate-filter canvases
  are not driven against the "Enable file viewing statistics tracking?" row.
- **Default gallery file limit.** The reference also gives a single
  `GalleryImport` the limit; hydrus-rs has no separate single-gallery-import
  object, so that recorded value (`gallery_file_limit.json` `gallery import`) is
  not replayed. A gallery page and a new subscription are.


## Options: search order, namespace colour selection, preview URL lines (#97)

- Options search lists the same matches as the reference's completer for the
  recorded queries (less the entries pinned in
  `oracle/fixtures/options_search_known_differences.json`) but in layout
  order; the reference lists them in the order Qt finds the widgets (the
  order they were made in).
- The preview window's top-right background draws the file's URLs after its
  locations by hydrus-rs's default (every URL class, unmatched URLs too); the
  reference's default shows none of the `basic` file's.
- Tab alignment: a row of tabs is 28 px thick, Qt's 27 px (compared to within
  1.5 px, against the recorded bar); the first tab starts 4 px in from the bar's
  start, Qt's at 0. The direction of rotated West/East labels is compared with
  the reference (where the ink of a label heavy at its start lies,
  `oracle/record_tab_presentation.py` `ink`).
- "Width of suggested tags columns": the lists' laid-out width, with the Manage
  Tags window squeezed as narrow as its layout lets it, equals the option for
  240 and 500, as the reference's. At the option's lower limit (20) our list
  table will not go narrower than its own minimum, so the list is wider than the
  reference's.
- "Autocomplete list height" (tag editing, and file search's two lists): the rows
  a list shows once laid out equal the option, compared with the reference's
  *size hint* (`rows * text height + 2 * frame`), not its laid-out height: Qt
  stretches or shrinks a list to fill its parent (the recordings' own laid-out
  heights, 342/1599/64 px for file search and 1291 px for every tag-edit setting,
  do not follow the option). The tag-edit recording uses a bare vertical layout
  as host, not the real Manage Tags dialog. The row is 22 px here and a font
  height in Qt, and our lists' padding differs from Qt's frame. Our tag-edit
  list is only as tall as its suggestions (fewer than the option's rows shrinks it).

- **A sidebar saved at width 0 and revealed** (Pages > sidebar > show/hide after
  "save current page's sidebar/preview size now" while hidden) shows nothing, as
  the reference does, but its preview is reported hidden too; the reference's
  preview widget there still reports itself visible, in a column of no width.

## Options > external programs (recheck notes)

- **Process timeout, hide terminal, text mode.** The editor's controls match the
  reference (`external_call_editor.json`), but no test shows the runtime
  (`run_process`, `test_call`) enforcing the timeout or text mode, and it kills at
  the exact timeout where the reference checks every 3 seconds.
- **Input rules.** A rule's string processor is not edited from the rule row in any
  test; it is put in the store and the editor reopened.

- **Memory maintenance runs the caches hydrus-rs has.** “Run fast memory
  maintenance” trims the decoded-image cache and the thumbnail caches; the
  reference's pulse also reaches its parsing cache, the network connection
  pools, the API's caches and the main window's menu updater, none of which
  exist here. “Run slow memory maintenance” does the closed pages;
  the reference's temp-path cleaning, thread-pool upkeep and Qt canvas-frame
  references are Python and Qt internals. The schedules (fast every minute, slow
  every five) start when the window opens, without the reference's ten-second
  first wait.
- **Simulating a wake touches this process and the daemon.** The reference has
  one process; here the client shows the popup and resets its idle timer, and
  the daemon (which owns the network engine and subscriptions) is asked to see a
  wake too, within about a second (that request is not tested end to end).

## External call process options and the processor editor (W5-2, 2026-10-14)

- **A call is stopped at its timeout.** The reference checks every 3 seconds
  (`SubprocessCommunicate`), so a call is stopped between its timeout and 3
  seconds after; hydrus-rs stops it at the timeout (the owner kept that). The
  report is the reference's. A stray child that keeps the pipes open after a
  timeout is not waited for, where the reference waits two seconds and then
  reports a possible zombie in the stderr part.
- **The rule row's string processor editor starts from the row's test
  input**, the value typed in the testing box (the parameter's example until
  it is changed); the reference always starts from the parameter's fixed
  example value.
- **Output is quoted as the text flag says**, as in the reference: text mode
  as text (invalid UTF-8 replaced), otherwise as bytes. Hide terminal acts only
  on Windows, as in the reference; deferred.
- **The maximum size of the trash** is trimmed oldest first; the reference's
  oldest 256 are deleted in CPython set order, so which files stay differs
  (the owner decided ours stands, 2026-10-14).
- **Processing steps: export.** A step hydrus-rs can't write in the
  reference's form (none it imports) says why under the step list; the
  reference's export never fails.

## Media viewer, duplicates daemons and the rebalance job (wave 5, W5-5)

- The viewer's window size and place are kept only when it closes with "Save
  media viewer window size and position on close" on. The reference also
  saves them a moment after every resize or move whatever that option says
  (`oracle/record_viewer_close_geometry.py`), so a viewer left a moment after
  a resize keeps the size there and here it does not.
- The viewer has no shortcut commands for forcing the mute or unmuting just
  here (`SIMPLE_PER_PLAYER_AUDIO_MUTE`, `_UNMUTE`, `_FLIP`), for zooming to
  100% or the canvas apart from switching, or for panning to the edges and
  centres. The forced mute is reached by the volume menu, as in the reference.
- After a drag, the reference's "zoom to canvas" keeps the dragged place
  (`oracle/record_viewer_pan_zoom.py`); the nearest command here, switching with
  z, goes to 100%, and from 100% to a centred fit.
- The similar-files search never rests less than 0.1 s between packets; the
  reference rests as little as its percentage computes. Working hard ends,
  as the reference's does, once nothing is left to search. The auto-resolution
  loop has no per-rule "work hard" and holds 10 s when it may not work, 60 s
  when it has no work left (the reference rests 600 s).
- The rebalance job's popup is dismissed at once when the job ends, so it
  cannot be read afterwards; the moves are counted from the folders instead.

"Induce a program crash" (Help > debug > tests, do not touch) asks the
reference's question (title "Are you sure?", the text "u wot mate I'll hook u
in the gabber", buttons "nice crash", "not a nice crash" and "forget it";
recorded in `oracle/fixtures/crash_question.json`). "Nice crash" panics on the
window's thread instead of calling `os.abort`: the crash log records the
panic with a backtrace and the process ends. (An `os.abort`, a signal or a
segfault in a native library leaves no log entry; a panic does.) "Not a nice
crash" does not repaint in a loop until Qt gives out; it panics a worker
thread, which the log records and the process survives. "Forget it" and
closing the question do nothing, as in the reference. The reference's other
entries in that submenu (the weekly UI, Client API and server tests, the visual
duplicates tuning suites, fake petition mode, the self-sigterms) are not
offered.

## Truncated images

Options > media playback > system > "Allow loading of truncated images" is
read by the decoders, on by default as in the reference (Pillow's
`LOAD_TRUNCATED_IMAGES`). Compared with `image_decoder_policies.json`
(`oracle/record_image_decoder_policies.py`), which holds the reference's
decoding of cut-off JPEG, PNG, GIF, WebP and BMP files with the option on and
off:

- On, a cut-off JPEG (libjpeg-turbo's premature-end handling), PNG, GIF or BMP
  loads what is there and the rest is filled as Pillow fills it: JPEG mid
  grey, PNG and BMP zeros (black, or palette entry 0), GIF the transparent or
  first palette index. Only whole scanlines (PNG, BMP) and whole sub-blocks
  (GIF) count, as in the reference. The pixels equal the recording.
- Off, those files are refused with the reference's "Looks like a truncated
  file that PIL could not handle!". A JPEG that only misses its end-of-image
  marker counts as cut off, as it does in the reference.
- A cut-off WebP is refused with the option on or off, as the reference does
  (libwebp does not decode partial files); a JPEG cut inside its header is
  refused too.
- The importer's thumbnail comes from the same decode. As in the reference, a
  file whose thumbnail cannot be made is still imported, but hydrus-rs stores
  no thumbnail for it (the reference stores its default one). The viewer,
  preview and archive/delete filter show no picture of such a file; what the
  reference's viewer shows for it was not recorded.
- The setting is read as each image is opened, not applied process-wide.
  Changing it drops the decoded-image cache and repaints open viewers and
  previews, as the reference's `SetEnableLoadTruncatedImages` clears its image
  and tile caches.
- A file is filled out to the size its header declares, so BMP and PNG refuse
  a header over Pillow's decompression-bomb limit (twice 89,478,485 pixels)
  before allocating anything, with Pillow's message. A tiny file that claims
  just under the limit still makes an image of that size, as it does in
  Pillow.
- Not compared: truncated TIFF, ICO, QOI and animated GIF/WebP frames (the
  reference never records them here); GIF and BMP follow the same rules.
- Only the first frame of a GIF follows the setting; frames of an animation
  decode as before.

## Lists' keys and pointer (`ListTable`, `ListKeys`)

Checked by `tests/gui/list_keys.rs` against `oracle/fixtures/list_keys.json`.

- **Enter activates through the current row.** The reference's activation
  acts on the selection whatever the current row is; hydrus-rs's lists
  activate through the current row, and only when it is selected. After
  ctrl+arrows have moved the current row off the selection, Enter does
  nothing here, where the reference would act on the rows still selected
  (so too when the window selected rows itself and the first row, current
  as in Qt, is not one of them). And many windows answer an activation by
  selecting the row given first (their `row-activated` clicks it, as a
  double-click's first press would; `client_api_admin.slint` for one), so
  Enter on a multi-selection there acts on the current row alone, where
  the reference acts on the whole selection. The pair lists of the
  duplicates auto-resolution review activate the current row, as their Qt
  table views do.
- **Qt's Ctrl+C copies the current cell; hydrus-rs copies its row's first
  cell.** Qt copies the cell of the column last clicked; hydrus-rs does
  not track a current column.
- **After a list is re-sorted, the current row is the same place, not the
  same item** (Qt's current index follows its item); a selected row is
  still selected, and the next arrow moves from where the current row now
  is.
- **The keys reach a window through the list's click callback.** Ctrl+A and
  ctrl+arrows (which move only the anchor) are clicks on two rows past any
  list's end (`list_selection::SELECT_ALL`, `MOVE_ANCHOR`), which
  `ListSelection::click` reads, so every list that selects through
  `ListSelection` takes them without wiring of its own. Lists that keep one
  row (the shortcut set editor, the tag display sources, the login
  script's test results, the database locations, the parser editors'
  content parsers) and the manage-tags suggestion lists ignore them, so
  Ctrl+A does nothing there; in the reference, Ctrl+A on a single-selection
  list does nothing too. The "select the defaults to add" list, whose click
  toggles a row, takes no keys at all (the reference's is a check list,
  where arrows move and Space toggles).
- **Lists not on the shared list.** The tag lists (#286) and the
  queue-style lists (`AddEditDeleteListBox`, `BetterQListWidget`) keep
  their own keys, covered by their dialogs.

## Recheck: leaves untagged (#97, 2026-11-03)

The last pass of the recheck took the tags off the leaves that could not be
proved sound; their tests stay and still run.

- **Get tables using definitions** lists hydrus-rs's own schema; the
  reference's lists its own, so there is nothing to compare (above, Database).
- **The command palette's media-menu rows** lack "copy bitmap" and "copy
  thumbnail bitmap" (the clipboard-bitmap exchange is deferred).
- **Eliding tab names** is drawn with hydrus-rs's own font metrics and tab
  sizes, so where a name is cut can't be compared with Qt's.
- **A modal popup** doesn't block the main window, and the variant that also
  hides the main window isn't there (above, Popups).
- **Closing pages**: closing the last page opens a new one where the
  reference leaves an empty notebook (above, Pages; #183).
- **The manage tags dialog's list** has no "tag display" switch in advanced
  mode (above, Manage tags).
- **The top hover's volume control**: its global and viewer mutes are
  compared with the recording, but what a press or drag on its slider sets is
  hydrus-rs's own geometry, not compared with the reference's slider.
- **Enter in a list** activates only when the current row is selected; the
  reference's tree lists act on the selection whichever row is current (with
  rows selected and the current one ctrl-deselected, the reference opens and
  hydrus-rs does nothing). Many lists' handlers act on the row they are given,
  so changing the shared `ListKeys` is a change to each of them. The search
  log's Ctrl+C is wired but not compared with a recording.
