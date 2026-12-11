# oracle

Tooling that runs the **reference implementation** (the Python hydrus client
in `hydrus/`) to record ground truth for the Rust implementation's tests.

Nothing in the Rust test suite runs Python: the outputs of these scripts are
committed under `oracle/fixtures/` and `oracle/recordings/`. Re-running a
script and committing a changed fixture is a deliberate, reviewable act.

`record_gui_format_backend.py` records actual backend bandwidth/gallery waits,
import size rejection, whole/range over-length responses and critical-drive
diagnostics while staging, saving, reopening and cancelling the two GUI
formatting controls. Time, wait decisions, response data and free space are
scripted inputs; the reference business handlers run unchanged.

## Setup

`scripts/setup-oracle.sh` does all of this (about 3 minutes in a fresh cloud
container; libmpv is needed because the client imports `mpv` at start). By
hand:

```sh
python3 -m venv ~/pyenv
~/pyenv/bin/pip install -r oracle/requirements.txt
# the reference client needs these at runtime, even headless:
sudo apt-get install -y libegl1 libgl1 libxkbcommon0 libfontconfig1 libdbus-1-3 ffmpeg libmpv2
export QT_QPA_PLATFORM=offscreen
```

## Scripts

`record_export_failure_prefix.py` runs the real manual-export worker on fresh
private databases, recording missing-source and sidecar failures, cancellation
after first/final copies, actual content-update batches and trash membership
after clean shutdown. It observes real MirrorFile and cancels real JobStatus
at fixed copy boundaries; dialog replies and worker scheduling are scripted.

| script | output |
|---|---|
| `record_namespace_entry_validation.py` | `fixtures/namespace_entry_validation.json` and namespace Add/Delete Qt PNGs: actual empty Apply/Return warning and retained input, subsequent valid entry, distinct whitespace handler path, and mixed protected/custom Delete No/Yes; preserves the earlier handler-level fixture |
| `record_work_scheduling.py` | `fixtures/work_scheduling.json`: when the reference's similar-files and auto-resolution managers work (idle state, switches, work hard), for how long and how long they rest |
| `record_slideshow_run.py` | `fixtures/slideshow_run.json`: the viewer's slideshow moving on with a held clock: plain, stopped, shuffled, once-through on a file with a duration |
| `record_viewer_hover_clicks.py` | `fixtures/viewer_hover_clicks.json`: real presses on the viewer's note panels (left edits, middle copies, right folds) and on the top-right hover's inbox icon |
| `record_collect_middle_click.py` | `fixtures/collect_middle_click.json`: a real middle press on a page's collect control, and a left one |
| `record_viewer_top_hover.py` | `fixtures/viewer_top_hover.json`: the top hover frame of the browser, archive/delete and duplicate filter canvases: each widget left to right (icon, tooltip, shown) per file, and every button clicked left and right with what followed (commands, canvas messages, menus, index, zoom, archive state) |
| `record_viewer_mute.py` | `fixtures/viewer_mute.json`: the viewer's volume submenu and the mute it hands the player, for the mutes and the forced mute |
| `record_viewer_pan_zoom.py` | `fixtures/viewer_pan_zoom.json`: the real media container zooming, panning and being dragged in an 800x600 canvas, and the frame going full screen |
| `record_viewer_close_geometry.py` | `fixtures/viewer_close_geometry.json`: what the viewer's frame keeps of its size on close, with the save-on-close option off and on |
| `dump_sidecar_json_export.py` | `fixtures/sidecar_json_export.json`: the JSON sidecar exporter's file for nested object names over several existing files |
| `record_rebalance_job.py` | `fixtures/rebalance_job.json`: the "move files now" job run with its stop time passed, cancelled, and to the end |
| `dump_constants.py` | `fixtures/constants.json`: file types, service types, enum codes |
| `dump_tag_cleaning.py` | `fixtures/tag_cleaning.json`: tag cleaning on awkward inputs |
| `record_predicate_custom_defaults.py` | `fixtures/predicate_custom_defaults.json`: actual Qt star actions across all 40 panel families, 1,600 comparability pairs, explicit-input precedence, immediate reset, owner-close persistence and actual ClientOptions serialization with an interior 3/5 rating for native import |
| `dump_system_predicates.py` | `fixtures/system_predicates.json`: search predicate parsing (system predicates and Client API tag lists) over a large corpus |
| `make_import_media.py` | `fixtures/import_media/`: small deterministic media corpus (committed) |
| `make_repository_fixture.py` | `fixtures/legacy_db/repositories.tar.gz` + manifest: `basic` with a tag and a file repository holding pending content |
| `make_fixture_db.py` | `fixtures/legacy_db/<name>.tar.gz` + `.manifest.json`: a populated reference database |
| `make_v697_fixtures.py` | `fixtures/legacy_db/v688_extended.tar.gz`, `v697_upgraded.tar.gz`, `v697_resaved.tar.gz` and `v697.expected.json`: `basic` given cookies, external calls and URL class parameters (by v688), then updated by the real v697 client, then with those objects saved again by v697; the v697 client's own reading of them. Needs a v697 checkout of the reference, outside this repository (`git clone --depth 1 --branch v697 https://github.com/hydrusnetwork/hydrus DIR`), named by `--hydrus697 DIR` or `HYDRUS697`; the oracle venv runs it. `hydrus/` stays v688 |
| `make_auto_resolution_pending.py` | `fixtures/legacy_db/auto_resolution_pending.tar.gz`: the auto-resolution database with eight more pairs pending in the semi-automatic rule that has two |
| `record_gallery_wait_options.py` | `fixtures/gallery_wait_options.json`: the reference's `TryToConsumeAGalleryToken` with the three wait options (download pages, subscriptions, watchers) set to different values on a real `ClientOptions`, time held still: which option each kind reads, and the strict `now > last + wait` rule |
| `record_error_delays.py` | `fixtures/error_delays.json`: the reference's `GalleryImport`, `WatcherImport` and `Subscription` meeting a network error (and a subscription with no import destination) at the default and a changed "Delay time on a ... error" option, time held still: the wait and the reason |
| `record_gallery_file_limit.py` | `fixtures/gallery_file_limit.json`: what the reference's "stop searching once this many files are found" option becomes in a new gallery page, a new gallery import and a new subscription (its first-sync limit is `min( 100, limit )`) |
| `record_bandwidth_reset.py` | `fixtures/bandwidth_reset.json`: the real "reset default bandwidth rules" on a manager with custom rules: the question, every context's rules before and after |
| `record_local_import_pause.py` | `fixtures/local_import_pause.json`: the review-files-to-import panel paused, resumed and stopped while paths wait to be parsed |
| `record_local_import_queue.py` | `fixtures/local_import_queue.json`: its "import now" (the publication, the new page, the files left or deleted, delete option off and on) |
| `record_parser_content_variants.py` | `fixtures/parser_content_variants.json`: the content parser editor edited to other tag namespaces and veto settings, the parser it hands back and what it parses |
| `record_parser_context.py` | `fixtures/parser_context.json`: the parser test panel's example parsing context (url, a variable, post_index) and "test parse" |
| `record_parser_fetch_http.py` | `fixtures/parser_fetch_http.json`: the parser test panels' fetch from a url over real HTTP (the page editor's and the generic panel's) with the real engine |
| `record_network_job_waits.py` | `fixtures/network_job_waits.json`: where the running reference engine holds real jobs (custom header pending, traffic paused, bandwidth used up, running, a second job on a one-slot domain, a gallery token taken, domain errors, just woke, a refused connection): the jobs list's position and the job's status |
| `record_network_connect_timeout.py` | `fixtures/network_connect_timeout.json`: a real job against a loopback listener whose accept queue is full (a connect that never opens), with "network timeout" at 1 and 3 seconds: how long it took and how it ended |
| `record_highlight_new_query.py` | `fixtures/highlight_new_query.json`: "highlight the new query" on and off at its two sites, a gallery page's query entry and the subscription gap downloader: the page's queries and which is highlighted after each |
| `record_parser_fetch_controls.py` | `fixtures/parser_fetch_controls.json`: the page parser editor's example fetch against a local server: a blank url box, its network job control while a request holds, cancel, one connection attempt, an invalid url, and the editor closed mid-fetch |
| `record_status_db.py` | `fixtures/status_db.json`: the main window's status bar database field and tooltip with the database thread held in a read, a write, a commit and paused; and the application-busy field with the thread pool's working threads stood in for and the clock held |
| `record_session_create.py` | `fixtures/session_create.json`: the session browser's create new (its dialog scripted), with and without repositories |
| `record_import_folder_example.py` | `fixtures/import_folder_example.json`: the import folder editor's filename tagging dialog: the example path, the output, the duplicate-service warning |
| `record_external_call_editor.py` | `fixtures/external_call_editor.json`: the reference's external call editor panels: the executable path questions, the PATH message, the input parameter rows and vetoes, the string processor button labels, the timeout control and flags, and Add |
| `record_cpu_busy.py` | `fixtures/cpu_busy.json`: the reference's `SystemBusy`/`CurrentlyIdle`/`GoodTimeToStartBackgroundWork` on scripted `/proc/stat` loads read by the real psutil |
| `record_trash_maintenance.py` | `fixtures/trash_maintenance.json`: the reference's `DAEMONMaintainTrash` on generated files of exact sizes trashed at scripted times |
| `record_shutdown_work.py` | `fixtures/shutdown_work.json`: the reference's `TryToExit` and `DoIdleShutdownWork` under each shutdown option, with the "Maintenance is due" question answered by script |
| `record_file_paths_options.py` | `fixtures/file_paths_options.json`: imported file permissions with "do not chmod" off and on, and the deferred physical delete with the recycle bin off and on |
| `record_archive_delete_reinbox.py` | `fixtures/archive_delete_reinbox.json`: `CommitArchiveDelete` under the archived-file delete lock and its reinbox option, then the trash emptied |
| `record_duplicates_quick_processing.py` | `fixtures/duplicates_quick_processing.json`: the duplicates page's pair sort/direction/group chooser and "quick and dirty processing" buttons |
| `record_auto_resolution_editor.py` | `fixtures/auto_resolution_editor.json`: the rule editor's name/pause/mode/max pending, unique naming, the hardcoded and visual comparator editors and the merge options' note settings dialog (the real nested panel) |
| `record_auto_resolution_resets.py` | `fixtures/auto_resolution_resets.json`: the auto-resolution tab's reset/regenerate/resync buttons with rules selected or none, with every rule's pair counts by status |
| `record_auto_resolution_pending.py` | `fixtures/auto_resolution_pending.json`: the review window's pending tab at ten pairs: fetch limits, select all, the confirmation, chunked progress texts and popups |
| `record_potential_pairs_resync.py` | `fixtures/potential_pairs_resync.json`: the preparation tab's "resync potential pairs to local physical storage" with files taken out of the local file tables first, the pairs before and after and the popup text |
| `dump_legacy_expectations.py` | `fixtures/legacy_db/<name>.expected.json`: what the reference reads from a fixture database, for `hydrus-legacy`'s tests |
| `build_scenarios.py` | `scenarios/*.json`: Client API conformance scenarios (declarative request lists) |
| `record_api.py` | `recordings/*.json`: the reference client's responses to each scenario |
| `dump_duplicate_merges.py` | `fixtures/duplicate_merges.json`: what duplicate decisions with metadata merges leave in the reference's database |
| `dump_note_merges.py` | `fixtures/note_merges.json`: note merging ("merge cleverly") on duplicate decisions |
| `dump_media.py` | `fixtures/media.json`: a generated media corpus and the reference's view of it |
| `dump_bandwidth.py` | `fixtures/bandwidth.json`: bandwidth trackers, rules and the manager stepped through time |
| `record_network_data.py` | `fixtures/network_data.json`: real Qt bandwidth/context/rule rows, current-job rows and reset questions |
| `record_network_sessions.py` | `fixtures/network_sessions.json`: real Qt session/cookie/header rows, editor validation and clear/delete questions |
| `record_clipboard_urls.py` | `fixtures/clipboard_urls.json`: real Qt clipboard watcher changes, independent switches, recognition and failure behavior on synthetic domains |
| `record_tag_archives.py` | `fixtures/tag_archives.json` and `tag_archive_*.db`: real Qt archive inspectors/confirmations, four hash kinds and scope conversion, pair-count gates and actual Python/native-codec/Python SQLite round trips (`--rust-executable`, standalone `archive_exchange_harness.rs` compiled with cached third-party SQLite only) |
| `record_popup_actions.py` | `fixtures/popup_actions.json`: actual Qt PopupMessage controls, current full clipboard/callable before refresh, repeated and cancelled callable, paused question visibility and both FinishAndDismiss replies |
| `record_tag_migration_progress.py` | `fixtures/tag_migration_progress.json`: real MigrationJob, settings panel and Qt popup phases/speed, independent close, pause/cancel/dismiss and strict delayed dismissal |
| `record_tag_migration_pause.py` | `fixtures/tag_migration_pause.json`: actual MigrationJob and Qt PopupMessage pause/resume/cancel with 11 identical entries in batches of three |
| `record_tag_migration_filter_summaries.py` | `fixtures/tag_migration_filter_summaries.json`: 12 actual Qt sibling/parent confirmations with equal, asymmetric and equal-text distinct filter rules |
| `record_tag_migration.py` | `fixtures/tag_migration.json`: real Qt migration controls/questions and reference mapping/pair destination changes |
| `record_downloader_interchange.py` | `fixtures/downloader_interchange.json` and `.png`: reference definition formats, recent version upgrades and Rust JSON/PNG exports loaded by Python |
| `record_subscription_add.py` | `fixtures/subscription_add.json`: real Qt separate gallery chooser and subscription editor acceptance/cancellation chain |
| `record_metadata_file_jobs.py` | `fixtures/metadata_file_jobs.json`: real accepted/rejected Qt metadata dialogs, actual temporary-file timestamp/extension workers, stepped prefix/cancellation, delayed/immediate popup publication and copy-fallback cleanup scheduling |
| `record_legacy_seed_caches.py` | `fixtures/legacy_seed_caches.json`: actual serialisable cache upgrades 1–7 and Qt legacy subscription list imports/exports; ordered URL/path histories, first-occurrence deduplication, timestamp/note migration, cached counts/examples, duplicate/complex-note preservation in Python and malformed-upgrade failures |
| `record_idle_timeout_constructors.py` | `fixtures/idle_timeout_constructors.json`: actual Qt raw imported seconds, fresh controls, abandoned drafts and unchanged UpdateOptions normalization for 0/59/119/60060/None |
| `record_image_cache.py` | `fixtures/image_cache.json`, authored RGB/RGBA PNGs and actual Options PNG: real Qt bytes/timeout/percentage staging/reopen and held actual ImageRenderer initialization showing estimate-to-loaded accounting, strict admission, soft overflow, LRU/expiry and policy changes |
| `record_thumbnail_cache.py` | `fixtures/thumbnail_cache.json` and PNG: actual Qt byte/unit and timeout controls, real DataCache LRU/soft-overflow/strict last-access/policy/clear boundaries and real Help/debug thumbnail-clear QAction/reset publication |
| `record_viewing_maintenance.py` | `fixtures/viewing_maintenance.json`: actual Qt global clear/cull callbacks, original questions/notices and reference SQLite culling for separate viewers, untouched timestamps/other canvases, zero/None bounds and invalid-rule rejection |
| `dump_metadata_flags.py` | `fixtures/metadata_flags.json`: the XMP, IPTC and software/source flags of the corpus and of `fixtures/metadata/` (images carrying those) |
| `dump_delete_lock.py` | `fixtures/delete_lock.json`: Client API deletes, duplicate deletes and trash emptying with the archived-file delete lock on, and each file's inbox state and domains after each |
| `dump_tag_rendering.py` | `fixtures/tag_rendering.json`: awkward tags as `RenderTag` shows them to the user under several presentation options |
| `dump_file_maintenance.py` | `fixtures/file_maintenance.json`: file maintenance on damaged files (wrong metadata, a wrong or forced type, lost hashes, unreadable, missing or altered content, wrong-size or missing thumbnails, stray copies) with the delete lock on: each file's record, disk state and queued jobs afterwards, what `missing_and_invalid_files` holds, and the URLs sent to be downloaded again |
| `dump_file_handling.py` | `fixtures/file_handling.json`: the corpus's transparency at each `file_has_transparency_strictness`, and its zips' types with comic book detection on and off |
| `dump_domains.py` | `fixtures/domains.json`: domain helpers over a public-suffix corpus |
| `dump_url_classes.py` | `fixtures/url_classes.json`: URL classes making referral URLs and next pages |
| `dump_gugs.py` | `fixtures/gugs.json`: gallery URL generators on random searches |
| `dump_formulas.py` | `fixtures/formulas.json`: parsing formulas on random documents |
| `dump_page_parsers.py` | `fixtures/page_parsers.json`: page parsers on random documents |
| `dump_string_processing.py` | `fixtures/string_processing.json`: string processors on random lists |
| `dump_cookie_jars.py` | `fixtures/cookie_jars.json`: cookie jars as the reference pickles them |
| `dump_import_options.py` | `fixtures/import_options.json`: import option defaults and layering |
| `dump_subscriptions.py` | `fixtures/subscriptions.json`: subscriptions and their queries' history as stored |
| `dump_sidecars.py` | `fixtures/sidecars.json`: sidecar routing between sidecar files |
| `dump_auto_resolution.py` | `fixtures/auto_resolution.json`: duplicates auto-resolution rules as stored, including the owner's own (`fixtures/user_auto_resolution_rules.txt`, as their client stored them) |
| `dump_visual_data.py` | `fixtures/visual_data.json`: the visual-duplicates computations, stage by stage |
| `dump_client_options_defaults.py` | `crates/hydrus-legacy/src/objects/client_options_defaults.json`: a new client's options object |
| `dump_casefold.py` | `crates/hydrus-core/src/casefold_table.rs`: Python's `str.casefold`, as a table |
| `record_info_lines.py` | `fixtures/info_lines.json`: each `basic` file's info lines (`GetPrettyMediaResultInfoLines`) at a fixed "now", all of them and the top hover frame's interesting ones, with a new client's options and with the info line options turned the other way |
| `record_thumbnail_selection.py` | `fixtures/thumbnail_selection.json`: v688's default thumbnail grid, on a page in the running reference, driven through a script of plain, ctrl and shift clicks, select all and none, the thumbnail shortcuts' focus moves and files leaving the page, with the files selected and focused after each step |
| `record_status_bar.py` | `fixtures/status_bar.json`: a page's status bar text (`_GetPrettyStatusForStatusBar`) at a fixed "now", for pages of the `basic` files (all, images, one type, animations, videos, one file, empty with and without a search's override) with several selections and each file alone, and with the single file info option off |
| `record_thumbnail_menu.py` | `fixtures/thumbnail_menu.json`: the thumbnail grid's right-click menu (its own `GetMenu`, as a tree of entries, separators and submenus) on pages of the `basic` files (all of them on two domains, the inbox ones, those only in "my files") with several selections, the trash's included |
| `record_viewer_menu.py` | `fixtures/viewer_menu.json`: the media viewer's right-click menu (its own `ShowMenuFromSignal`, captured rather than shown, as a tree, its volume slider as `{"slider", "value"}` and checkable entries as `{"check", "checked"}`) for several of the `basic` files in a viewer on "my files" and on "all local files" (the trash's included), with what the menu reads from the viewer: its zoom, its canvas fit, whether it is at its largest, whether it is fullscreen, and what plays the file |
| `record_slideshow.py` | `fixtures/slideshow.json`: the period the media viewer's slideshow bends to for a file that plays (its own `_CalculateAnySpecialSlideshowPeriodForCurrentMedia`, on a stand-in viewer) for many durations, periods and sets of the slideshow options, with whether it tells the player to stop at the file's end and whether it stops the slideshow; and the slideshow submenu (`ShowMenuFromSignal`'s, its checkable entries as `{"check", "checked"}`) in a viewer of the `basic` files as its slideshow starts, stops, resumes and shuffles |
| `record_import_status.py` | `fixtures/import_status.json`: how the reference words importers' progress, by its own functions: a file log's status (`FileSeedCacheStatus.GetStatusText`, in full and short, with the short summary's new and deleted counts each way) and its `GetValueRange`, and a search log's (`GenerateGallerySeedLogStatus`), for 401 sets of counts by status; tab names, by the notebook's own `_RefreshPageName` on stand-in pages, importers and notebooks of many names, file counts and import progresses, under each option that shapes them; and a download's line, by the reference's own `NetworkJobControl._Update` on stand-in jobs of many statuses, sizes, speeds and states (its left and right texts, gauge and cancel button) |
| `record_media_sort.py` | `fixtures/media_sort.json`: the `basic` files on "my files" and "all local files" as a page sorts them (`MediaList.Sort`, with the options' fallback sort), by every system sort but random, the options' namespace sorts and two more, and each rating service, both ways; and the options' default, fallback and namespace sorts |
| `record_media_collect.py` | `fixtures/media_collect.json`: the `basic` files on "my files" collected as a page collects them (`MediaList.Collect`) by namespaces and rating services, unmatched files collected or left single, then sorted (`MediaList.Sort`) by every system sort but random, the options' namespace sorts and each rating service, both ways: each item a file or a collection's files in order (collected in the page's order, where the reference's order is arbitrary) |
| `record_media_tests.py` | `fixtures/media_tests.json`: in-memory predicate tests on the `basic` fixture's files |
| `record_rating_svg.py` | `fixtures/rating_svg.json`: rating services' SVG icons (bundled, custom, missing) |
| `record_render.py` | `fixtures/render.json`: `/get_files/render` of each kind of static image, as pixels |
| `record_ugoira_render.py` | `fixtures/ugoira_render.json`: `/get_files/render` of the corpus's ugoiras as APNG and animated WebP, with and without timing notes: headers, and each frame's duration, size and pixels |
| `record_viewer_zoom.py` | `fixtures/viewer_zoom.json`: the media viewer's zooms (`CalculateCanvasZooms`) for files of several types and sizes in several canvases, with a new client's options and with changed zoom levels and per-filetype rules (the changed options object included) |
| `record_url_class_search.py` | `fixtures/url_class_search.json`: searches by URL class, through the Client API and in memory |
| `record_search_undo_locked.py` | `fixtures/search_undo_locked.json`: actual populated lock keeps badge/media during synchronized Undo; hidden namespaces still have raw history menu names (executed 2026-10-04 19:56:17 UTC) |
| `record_system_or_activation.py` | `fixtures/system_or_activation.json`: actual main/basic OR result activation, Shift/normal, seeded drafts, system accept/Cancel, outer Cancel, recents, global history and actual DB query counts (18 cases; executed 2026-10-04 20:22:54 UTC) |
| `record_search_predicate_undo.py` | `fixtures/search_predicate_undo.json`: actual Qt frame-global histories, QAction visible-page toggles, OR, editor cancellation, close/restore, clear confirmations, hidden locked query and empty notebook (20 events; executed 2026-10-04 19:44:59 UTC) |
| `record_incremental_number_boundaries.py` | `fixtures/incremental_number_boundaries.json`: actual IncrementalTaggingPanel initial/clamp boundaries, long ASCII/Unicode leading-zero inputs, Qt signed-integer overflow and Python raw-preview digit-limit failures (executed 2026-10-04 21:00:55 UTC) |
| `record_options_geometry_lifecycle.py` | `fixtures/options_geometry_lifecycle.json`: actual DialogManage + all Options pages on Cancel/X/unchanged Apply/own-frame reset; accepted geometry is saved before the frame table commits |
| `record_filename_simple_paths.py` | `fixtures/filename_simple_paths.json`: actual FilenameTaggingOptions.GetTags with Python posixpath/ntpath backends and real controller filtering; records preserved/dropped `srv` prefixes and mixed Windows separators (path-backend evidence, no Windows Qt execution) |
| `record_similar_files.py` | `fixtures/similar_files.json`: the similar-files search on generated near-duplicates |
| `record_auto_resolution.py` | `fixtures/auto_resolution_run.json` + `legacy_db/auto_resolution.tar.gz`: auto-resolution rules run on generated files |
| `record_downloads.py` | `fixtures/downloads.json`: the downloader against a local fake site |
| `flows.py` | the harness for user flows (`docs/rust/FLOWS.md`): a fake booru in phases, its downloader, scripted dialogs, waiting until idle, popups shown, the normalised end state |
| `record_flow_subscription.py` | `fixtures/flow_subscription.json`: flow 1, a subscription added through the real manage subscriptions, chooser and edit dialogs, run, then checked again from the dialog once the site has a new post; each step's dialog rows, subscription logs, files, popups and requests |
| `record_flow_download.py` | `fixtures/flow_download.json`: flow 2, a post's URL entered on a new URL downloader page, then its thumbnail tagged through the real manage tags dialog, archived and deleted through the real delete files dialog; each step's page file log and thumbnails, the file, popups and requests |
| `record_import_folder.py` | `fixtures/import_folder_run.json` + `legacy_db/import_folder.tar.gz`: an import folder run |
| `record_export_folder.py` | `fixtures/export_folder_run.json` + `legacy_db/export_folder.tar.gz`: export folder runs |
| `dump_gui_sessions.py` | `fixtures/gui_sessions.json`: GUI sessions, their pages and the downloaders in them, with the reference's reading of each |
| `make_bench_db.py` | a large synthetic library in the reference, for benchmarks |
| `add_bench_duplicates.py` | duplicate groups and potential pairs at the target install's scale, added to a benchmark library |
| `bench_api.py` | timings of a Client API request mix against the reference and hydrus-rs |

## The driver

`record_mixed_login_packages.py` records the actual mixed downloader export
panel's registered login chooser (Cancel, selected Add and remaining choices),
nested-GUG/class/parser dependencies, summary confirmation and real
PNGExportPanel.Export. The real mixed import panel ingests that PNG, records
decline/accept, script key/name duplicate comparison and existing-domain link
updates while retaining dummy saved credentials/activation/delay. It leaves new
example domains unconfigured. Real chooser/PNG dialogs are answered by Qt timers;
business handlers and transport functions remain unchanged. Fixtures:
`mixed_login_packages.json` and `mixed_login_packages.png`. Native regression
sources await hosted CI; no Cargo build is needed to execute this recorder.

`hydrus_driver.py` boots the unmodified reference client **in-process** with an
offscreen Qt platform, then runs a hook on a worker thread with the live
controller and the client's own Client API (enabled on a local port with fixed
oracle access keys). When the hook returns, the client shuts down through its
normal SIGTERM path and the driver waits for the database to close. One boot
per process; use `run_in_subprocess` for more.

To keep recordings reproducible the driver turns off the reference's
background similar-files search (it adds potential pairs at unpredictable
moments) and pins the member it picks at random to stand for a duplicate
group whose king is out of view to the lowest file id, as hydrus-rs does.

Fixture databases are populated through the same paths real use takes: the
Client API wherever possible, and controller `Write` commands for the rest
(services, siblings/parents, display application, similar-file search).

## Conformance scenarios

A scenario is a list of HTTP requests against a fixture database. Every
scenario is recorded on a fresh boot of a fresh copy of its fixture: even
"read-only" requests can have side effects in the reference (asking for an
unknown hash's thumbnail assigns it a file id), so sharing boots would make
recordings depend on scenario order. The Rust conformance runner
(`crates/hydrus-api/tests/conformance.rs`) replays the same JSON against an
imported copy of the same fixture and diffs the responses.

Request placeholders: `{MEDIA}` becomes the absolute path of
`fixtures/import_media`. Response normalisation: the recording db dir's
absolute path becomes `{DB_DIR}`, and `{MEDIA}` likewise. Binary bodies are
recorded as sha256 + length.

Where the reference is wrong (a bug users would not rely on), the Rust side
does not copy it: the difference is recorded in `docs/rust/DIFFERENCES.md`.

`record_service_bulk.py` records actual local trash clear/undelete and like,
numerical and inc/dec rating-clear panels on a freshly unpacked basic fixture,
including declined/accepted exact questions, enabled controls and reopened
counts. Reference cached rating values intentionally remain recorded separately
from database-backed service counts because bulk rating writes suppress media
content publication. No remote service is exercised.

`record_service_deleted.py` captures physical-storage review's exact two-stage
record-clear decisions, accepted store updates, local domain counts and import
status of a permanent deletion versus a trash file (executed 2026-10-04 21:43:09
UTC on a freshly unpacked basic fixture). The review panel PNG is recorded too.

`record_rating_preview_one_star.py` records four actual numerical example controls
on an uncommitted duplicate of the imported service with allow-zero disabled.
Centre clicks, one/seven-star changes and checkbox toggles capture both rendered
fractions and the separate saved one-star normalization. Executed 2026-10-04
22:14:39–22:14:41 UTC on a freshly unpacked basic fixture; no preview/conversion
hooks or registered services were changed. Fixture: `rating_preview_one_star.json`.


`record_service_rating_preview.py` opens the actual local like/dislike, numerical
and inc/dec service configuration panels on a copied basic fixture. It records
four independent sample controls, normal/right/middle-click decisions, live
colour/shape/star-count/padding/fraction updates, opening numerical conversion,
empty example persistence values and unchanged original services. The counter's
real edit-value dialog receives scripted accept/cancel decisions. Qt example PNGs
are saved beside `service_rating_preview.json`; no fixture service edits commit.


`record_rating_preview_pointer.py` dispatches real Qt numerical example pointer
presses, held left-button motion, outside movement/presses, release, ordinary
motion and clicks on painted fraction text, for all three opening fraction sides.
It records whole-widget positions/dimensions, fractions and the unchanged second
sample, preserves original fixture services, and saves a populated drag-state PNG.

`record_rating_context_sizes.py` drives the four real RatingsPanel double-spin
boxes, their editingFinished consumers, UpdateOptions, reopened controls and
actual option serialization. Six cases cover defaults, independent fractional
values, both bounds and binary half boundaries: 31.755 → 31.75, 6.125 → 6.13
and 12.125 → 12.13. Real RatingLike/Numerical/IncDec dialog and preview
controls capture pixel sizes, including five-digit counter widths; the actual
Manage Ratings dialog captures all three sizes and held-right/left mouse moves.
An abandoned detached Options draft preserves saved values. Executed successfully
2026-10-04 23:04:43–23:04:45 UTC via the serialized `with-oracle` helper, on a
freshly unpacked basic fixture with clean reference shutdown. The fixture and
inspected PNG are `rating_context_sizes.json` and `rating_context_sizes.png`. No
rating handlers or registered services were replaced; the dialog was cancelled.


The rating pointer recorder additionally dispatches mixed Left+Right presses,
Right release with Left still held, continuing/outside/re-entered Left motion,
Left release, and right-only dragging. It captures the reference's Left-priority
press routing. Native delivered in-widget chord movement is covered; Slint's
loss of capture after Right release remains a documented cross-edge limitation.


`record_notes_preferences.py` records the real Notes Options checkboxes through
UpdateOptions, serialization and reopened panels; an abandoned draft preserves
the saved values. The actual Manage Notes cog is materialized from its own
menu template and real QAction triggers invert live global preferences. Unicode
editor cursors, tab retention, future-note creation through actual Paste, keyboard
insertion, six copy variants (including empty-current JSON/plain text), and actual
NotePanel middle mouse events capture the consumers. Both real modal DialogEdit
Cancels close their owners through recorded dirty-note confirmations while keeping
changed preferences; reopened menus/cursors and serialized flags are captured.
Actual cog mouse clicks confirm right-click opens nothing and left-click opens a
fresh menu, including after another preference owner changes the saved cursor
flag. Popup presentation alone is observed; the real button and menu creation
remain active. Executed successfully 2026-10-04 23:48:17–23:48:20 UTC via serialized `with-oracle`,
on a fresh basic fixture with clean shutdown. `notes_preferences.json` and its
inspected PNG contain the evidence. Clipboard input/publication and notifications
are supplied/observed; no note handler or registered file content is replaced.

`record_tag_suggestions.py` records the real Options tag-suggestions controls and
per-service most-used list handlers, then the real SuggestedTagsPanel for both
layouts and all four default choices with related/lookup disabled. It captures
two-service retained edits/removal, Apply/reopen/cancel, filtered current tags,
add-only selected activation, recent data and a populated PNG. Recent worker
scheduling alone is made synchronous; real reads/publishers and all parsing,
sorting, list, options and activation handlers remain intact. Run with the shared
oracle lock on a fresh basic fixture.

`record_duplicate_colours.py` drives real `DuplicatesPanel` NoneableSpinCtrl
and checkbox fields, UpdateOptions/serialisation/reopen, and an abandoned page
draft. It creates a real `CanvasFilterDuplicates` over the basic fixture's
transparent PNG A and opaque JPEG B, switches with `SwitchMedia`, and records
its colour generator and `StaticImage._DrawBackground` painter. No canvas
business handler or colour function is replaced. The final v688 offscreen run
used `/workspace/parallel/with-oracle` on 2026-10-05 00:18:52–00:18:54 UTC;
`duplicate_colours.json` has five Options cases, 143 colour cases and eight
canvas cases; `duplicate_colours.png` is the actual Qt canvas. The sandbox's
unrelated Client API bind failed; recording and clean client shutdown completed.
The abandoned Qt page is not a claim of the full Manage Options modal Cancel
path; native tests separately cover the actual Options owner Cancel route.

`record_read_tag_tabs.py` additionally records literal `system:inbox` and
wildcard-parent activation through the actual favourite list, child activation/
exclusion/removal, and restored negative tag contexts. Its independent `inbox`
chain establishes that Qt cleans descendant lookup spelling in
`GetDescendantsForTags`/`GetTagId`, while preserving the literal active predicate.
The final offscreen run completed on 2026-10-05 at 03:46:56–58 UTC via
`with-oracle` on a fresh basic fixture with clean shutdown. The unrelated
sandbox Client API socket bind failed; the DB/Qt recording completed.
Native/model replay assertions were authored without local Cargo builds, Rust
tests or mutation runs. This is boundary evidence, with no new parity claim.

`record_import_work_slots.py` records the actual ImportingPanel's five 1–500
controls, staged/save/serialization/reopen/abandoned draft boundaries and raw
loaded integer normalization on unchanged Apply. Real ClientController named
AcquireThreadSlot/ReleaseThreadSlot and limit refresh exercise capacity two,
shrink below running counts, strict admission after release, and growth to three
for every category. It authors no network request. The final offscreen run
completed 2026-10-05 04:17:32–04:17:34 UTC with clean shutdown on a fresh basic fixture;
the unrelated sandbox Client API socket bind failed. The inspected actual Qt
image is `import_work_slots.png`; evidence is `import_work_slots.json`.
Constructor spinner seeds are 5/15/5/15/10, but real ClientOptions defaults loaded
into them are 15/5/15/5/10. Authored Rust/native/downloader tests remain unrun
locally and require hosted CI before the five proposed control claims promote.

`record_existing_tags_filter.py` drives the real per-service
`_EditOnlyAddExistingTagsFilter` action. Qt timers answer actual modal dialogs;
editor, business handlers, serialization and database reads are unchanged.
Synthetic current tags on fixture files distinguish selected-service counts
from another service, and parsed from additional candidates. It records child
Cancel/accept, automatic enablement, saving/reopening the typed service options,
and `GetTags` consumers with enabled/disabled gates. The final offscreen run
completed 2026-10-05 04:35:36–38 UTC with clean shutdown; its unrelated sandbox
Client API bind failed. Evidence is `existing_tags_filter.json` and the inspected
actual Qt `existing_tags_filter.png`. Rust/native/importer replay assertions are
authored for hosted CI and were not run locally.

`record_subscription_import_flow.py` records the actual subscription list's
permitted-type filtering and ordered clipboard/JSON/PNG import handlers on a
fresh basic fixture. Eleven cases cover nested valid/wrong-type packages,
missing-log rejection, warning and information counts, final selection, accepted
prefixes before invalid/unreadable files, and one future-version warning while
subsequent files continue. Full exported histories and the registered Python
class names are retained. The final offscreen run completed 2026-10-05
04:42:25–04:42:30 UTC under the shared oracle lock with clean shutdown; the
unrelated sandbox Client API socket bind failed. Synthetic subscriptions use
only fixture URLs. Business loading/import/export handlers are unmodified;
clock, fresh-name generation, clipboard text availability and user dialogs are
held or recorded. Authored codec/native/Store replay and owner cancellation
regressions await hosted CI. Clipboard bitmap precedence, drops, native error
bodies and full unrelated-object payload validation remain outside this slice;
subscriptions-exchange stays Partial with zero completion credit.

`record_shortcut_capture.py` drives the actual EditShortcutAndCommandPanel and
its keyboard/mouse widgets through Qt events. `shortcut_capture.json` records
56 steps: both non-number numpad policies, sorted modifiers/effective event
flags, Unicode casefold, number/Return/Enter/arrow keypad identities, modifier
keys, Backtab, F24 and ignored null; both mouse label policies, six buttons,
press/release choice, double-click, strict accumulated small wheel values and
horizontal rejection. The final offscreen run completed 2026-10-05
05:18:09–05:18:12 UTC on a fresh basic fixture via `with-oracle`, with clean
shutdown. The unrelated sandbox Client API socket bind failed. Qt style values
were 400 ms and five pixels; recording those values does not prove a Winit
fallback matches native Qt double-click or angleDelta semantics. Mouse remains
Partial/0. Model/native persistence, Cancel/stale ownership and main/viewer
consumer assertions are authored for hosted CI, without local Rust execution.

`record_popup_question_layout.py` drives actual private Qt PopupMessage instances at fixed32, variable16 and fixed16 character caps, with a long question and clipboard/callable/cancel controls. It records card/control rectangles, the question label's actual non-wrapped policy and real Cancel results; the variable16 PNG is captured before Cancel. The serialized offscreen run completed cleanly 2026-10-05 12:54:13–12:54:16 UTC on a copied basic fixture (private API listener disabled). No reference handlers or geometry are replaced. Native full-button bounds/render/pointer regressions are authored for hosted execution, with no local Rust run.

`record_debug_delayed_popup.py` triggers the genuine Help/debug QAction twice one second apart, forwards the real controller CallLater and pub unchanged, and records actual background SingleJob deadlines/publications while Main is hidden. The real message manager presents both jobs after re-show; its populated PNG is `debug_delayed_popup.png`. Exact delay arguments are five seconds; observed arrivals were 5054.124 ms and 6002.523 ms after the first launch (second launch1001.516 ms). The unmodified reference scheduler/clock ran cleanly 2026-10-05 13:14:50–13:14:59 UTC under the shared oracle lock on a fresh private basic fixture with its API listener disabled. No fake delayed tasks or JobStatus setters are drained. Native exact-deadline, overlap, persistence, long-producer coexistence and lifetime tests are authored only; no local Rust execution.

`record_ffmpeg_timeout.py` records real Qt timeout controls and actual reference metadata/version calls against a disclosed delayed local executable, including immutable deadlines and three-second polling.

`record_viewer_prefetch.py` records the three real SpeedAndMemoryPanel spinboxes,
caption/warning, serialized save/reopen and Cancel, actual CanvasMediaListNavigable
circular neighbour order and hidden/shown `_MaintainNeighbourPrefetch`, and real
ImageRendererCache/DataCache one-miss/readiness and atomic finished-only flush
behavior. Real PIL initialization uses the existing image_cache PNG corpus;
only renderer CallToThread is held to expose pending work. Detached cache clocks
and suppressed automatic finished-image event delivery make explicit passes
replayable without editing the reference or changing decoder policy.

### Dimensions preset acceptance

`QT_QPA_PLATFORM=offscreen python oracle/record_dimensions_presets.py` boots a
fresh private basic fixture and activates all nine dimensions preset buttons in
the actual `FleshOutPredicates` modal consumer. It records ordered accepted
predicates, live recent-history updates, cancellation and an actual dialog PNG in
`fixtures/dimensions_presets.*`. It uses real Button.click signals, without
replacing reference behavior; it does not claim physical-pointer input or
post-restart Qt history persistence. Native tests add actual pointer replay and
reopened-store persistence.
