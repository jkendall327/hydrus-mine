//! Database > locations (hydrus-gui-model's `database_locations`, the
//! store's `storage_locations`): the list of media locations, changing
//! their weights, limits and the thumbnail override, and "move files now"
//! off the UI thread with a cancellable popup.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use hydrus_gui_model::database_locations::{self as model, Disk};
use hydrus_gui_model::list_selection::ListSelection;
use hydrus_store::Store;
use hydrus_store::popups::{self, Job};
use hydrus_store::storage_locations::{self as storage, Review};
use slint::{ComponentHandle as _, ModelRc, SharedString, VecModel};

use crate::{DatabaseLocationsWindow, LocationMaxSizeWindow, TableRow};

/// The window and its child, while open.
#[derive(Default)]
pub(crate) struct Slot {
    window: Option<DatabaseLocationsWindow>,
    max_size: Option<LocationMaxSizeWindow>,
    runtime: Option<crate::ChoiceButtonsWindow>,
    custom: Option<crate::EditValueWindow>,
    granularity: crate::granularity_window::Slots,
    /// Waits for a "move files now" job to end, to open the window again.
    job: Option<slint::Timer>,
    /// How the window ends (the dialog helper's), while it is open.
    dialog: Option<crate::dialog::Dialog<DatabaseLocationsWindow>>,
}

/// A warning of the dialog's own (`ShowWarning`), which it waits on.
fn warn(slots: &Slots, text: &str) {
    let dialog = slots.borrow().dialog.clone();
    match dialog {
        Some(dialog) => dialog.message("Warning", text),
        None => crate::debug_actions::message("Warning", text),
    }
}

/// A yes/no question of the dialog's own (`GetYesNo`), which it waits on.
fn ask(slots: &Slots, question: &str, yes: impl FnOnce() + 'static) {
    let dialog = slots.borrow().dialog.clone();
    if let Some(dialog) = dialog {
        dialog.ask(question, yes);
    }
}

pub(crate) type Slots = Rc<RefCell<Slot>>;

thread_local! {
    // (the windows most recently opened, for tests to drive)
    static OPENED: RefCell<slint::Weak<DatabaseLocationsWindow>> = RefCell::new(slint::Weak::default());
    static MAX_SIZE: RefCell<slint::Weak<LocationMaxSizeWindow>> = RefCell::new(slint::Weak::default());
    static RUNTIME: RefCell<slint::Weak<crate::ChoiceButtonsWindow>> = RefCell::new(slint::Weak::default());
    static CUSTOM: RefCell<slint::Weak<crate::EditValueWindow>> = RefCell::new(slint::Weak::default());
}

/// The locations window most recently opened, while it exists.
pub fn opened() -> Option<DatabaseLocationsWindow> {
    OPENED.with(|w| w.borrow().upgrade())
}

/// The maximum-size editor most recently opened, while it exists.
pub fn max_size_window() -> Option<LocationMaxSizeWindow> {
    MAX_SIZE.with(|w| w.borrow().upgrade())
}

/// The custom run time editor most recently opened, while it exists.
pub fn custom_runtime_window() -> Option<crate::EditValueWindow> {
    CUSTOM.with(|w| w.borrow().upgrade())
}

/// The "how long to run" question most recently asked, while it exists.
pub fn runtime_question() -> Option<crate::ChoiceButtonsWindow> {
    RUNTIME.with(|w| w.borrow().upgrade())
}

struct State {
    store: Arc<Store>,
    ask: crate::menu_bar::Ask,
    review: Review,
    selection: ListSelection<usize>,
    ascending: bool,
}

/// A scripted clock, for tests: the first time asked is `first`, every later
/// one is `then`. `None` is the system's. It belongs to the thread that sets it
/// (a test's own window) and the job that thread starts, so tests running side
/// by side cannot spend each other's script.
type Clock = std::sync::Arc<std::sync::Mutex<(Option<i64>, i64)>>;

thread_local! {
    static SCRIPTED_CLOCK: RefCell<Option<Clock>> = const { RefCell::new(None) };
    // (what the next job's worker tells of each status it shows, for tests)
    static WATCH: RefCell<Option<crate::granularity_window::Watch>> = const { RefCell::new(None) };
}

/// Have the next "move files now" job this thread starts tell `watch` of each
/// status it shows, once that status is in its popup (for tests, to act as the
/// job goes).
#[doc(hidden)]
pub fn watch_next_job(watch: crate::granularity_window::Watch) {
    WATCH.with(|w| *w.borrow_mut() = Some(watch));
}

#[doc(hidden)]
pub fn script_clock(script: Option<(i64, i64)>) {
    SCRIPTED_CLOCK.with(|c| {
        *c.borrow_mut() = script
            .map(|(first, then)| std::sync::Arc::new(std::sync::Mutex::new((Some(first), then))));
    });
}

/// This thread's scripted clock, to hand to a job it starts.
fn scripted_clock() -> Option<Clock> {
    SCRIPTED_CLOCK.with(|c| c.borrow().clone())
}

fn now(clock: Option<&Clock>) -> i64 {
    if let Some(clock) = clock {
        let mut clock = clock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let then = clock.1;
        return clock.0.take().unwrap_or(then);
    }
    hydrus_core::TimestampMs::now().millis() / 1000
}

impl State {
    fn reload(&mut self) {
        match self.store.read(storage::review) {
            Ok(review) => self.review = review,
            Err(e) => eprintln!("could not read the locations: {e}"),
        }
    }

    fn order(&self) -> Vec<usize> {
        // (as the reference lists them: the weighted, the thumbnail location, and any that hold
        // folders)
        let mut order: Vec<usize> = (0..self.review.locations.len())
            .filter(|&i| {
                let l = &self.review.locations[i];
                l.weight > 0
                    || l.thumbnail_override
                    || l.files_share > 0.0
                    || l.thumbnails_share > 0.0
            })
            .collect();
        if !self.ascending {
            order.reverse();
        }
        order
    }

    fn selected(&self) -> Option<&storage::Location> {
        self.selection
            .one()
            .and_then(|i| self.review.locations.get(i))
    }

    fn write(
        &mut self,
        f: impl FnOnce(&rusqlite::Connection) -> hydrus_store::Result<()> + Send + 'static,
    ) {
        if let Err(e) = self.store.write_and_refresh(move |ctx| f(ctx.conn())) {
            crate::debug_actions::message("Warning", &e.to_string());
        }
        self.reload();
    }
}

fn show(window: &DatabaseLocationsWindow, state: &State) {
    let review = &state.review;
    let thumbs = state.store.snapshot().thumbnails;
    let estimates = model::thumbnail_estimates(
        review.total_files,
        thumbs.bounding_width,
        thumbs.bounding_height,
    );
    let ideal = model::ideal(review);
    let override_set = review.locations.iter().any(|l| l.thumbnail_override);
    let db_dir = state.store.dir();
    let rows: Vec<TableRow> = state
        .order()
        .into_iter()
        .map(|i| {
            let location = &review.locations[i];
            let disk = if location.path.is_dir() {
                fs4::available_space(&location.path).map_or(Disk::Unknown, Disk::Free)
            } else {
                Disk::Missing
            };
            let cells = model::row(
                location,
                ideal.get(i).copied().unwrap_or(0.0),
                review,
                estimates.1,
                override_set,
                db_dir,
                disk,
            );
            TableRow {
                cells: ModelRc::new(VecModel::from(
                    cells
                        .into_iter()
                        .map(SharedString::from)
                        .collect::<Vec<_>>(),
                )),
                selected: state.selection.is_selected(i),
            }
        })
        .collect();
    window.set_rows(ModelRc::new(VecModel::from(rows)));
    window.set_ascending(state.ascending);
    window.set_buttons(ModelRc::new(VecModel::from(
        model::buttons(review, state.selected()).to_vec(),
    )));
    let db_bytes =
        std::fs::metadata(db_dir.join(hydrus_store::store::DB_FILE_NAME)).map_or(0, |m| m.len());
    let install = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|p| p.display().to_string()))
        .unwrap_or_default();
    window.set_components(ModelRc::new(VecModel::from(
        model::component_lines(
            &install,
            &db_dir.display().to_string(),
            db_bytes,
            review.total_bytes,
            estimates,
        )
        .into_iter()
        .map(SharedString::from)
        .collect::<Vec<_>>(),
    )));
    let thumbs_location = review
        .locations
        .iter()
        .find(|l| l.thumbnail_override)
        .map(|l| l.path.display().to_string());
    window.set_can_clear_thumbnails(thumbs_location.is_some());
    window.set_thumbnail_location(thumbs_location.unwrap_or_else(|| "none set".into()).into());
    let granularity = state
        .store
        .read(hydrus_store::storage::FileStorage::load)
        .map_or(2, |s| s.granularity());
    window.set_granularity(model::granularity_label(granularity).into());
    let work = state
        .store
        .read(storage::next_move)
        .ok()
        .flatten()
        .is_some();
    window.set_rebalance_status(model::rebalance_label(work).into());
    window.set_can_rebalance(work);
}

/// Open the window (or show it again).
pub(crate) fn open(
    store: &Arc<Store>,
    ask: crate::menu_bar::Ask,
    slots: &Slots,
) -> Result<(), slint::PlatformError> {
    if let Some(window) = slots.borrow().window.as_ref() {
        return window.show();
    }
    let window = crate::app_title::new::<crate::DatabaseLocationsWindow>()?;
    // (a `DialogNullipotent`: its close button is its OK, keeping
    // `regular_dialog`; Escape and its window's close cancel it)
    let ended = crate::dialog::Dialog::new(&window);
    window.set_window_title(model::TITLE.into());
    window.set_warning(model::WARNING.into());
    let mut state = State {
        store: store.clone(),
        ask,
        review: Review::default(),
        selection: ListSelection::default(),
        ascending: true,
    };
    state.reload();
    let state = Rc::new(RefCell::new(state));
    let refresh: Rc<dyn Fn()> = {
        let weak = window.as_weak();
        let state = state.clone();
        Rc::new(move || {
            if let Some(window) = weak.upgrade() {
                show(&window, &state.borrow());
            }
        })
    };
    window.on_clicked({
        let (state, refresh) = (state.clone(), refresh.clone());
        move |row, control, shift| {
            // (one at a time: the shared list's Ctrl+A and ctrl+arrows mean
            // nothing here)
            if crate::list_selection::is_key(row) {
                return;
            }
            if let Ok(row) = usize::try_from(row) {
                let mut s = state.borrow_mut();
                let order = s.order();
                // (one at a time, as the reference's list selects)
                s.selection.click(&order, row, false, false);
                let _ = (control, shift);
            }
            refresh();
        }
    });
    window.on_sort({
        let (state, refresh) = (state.clone(), refresh.clone());
        move |_, ascending| {
            state.borrow_mut().ascending = ascending;
            refresh();
        }
    });
    window.on_activated({
        let weak = window.as_weak();
        move |row| {
            if let Some(window) = weak.upgrade() {
                window.invoke_clicked(row, false, false);
                window.invoke_action("max".into());
            }
        }
    });
    // (its own callbacks hold the slots weakly: the slots hold the window)
    window.on_action({
        let (state, refresh, slots) = (state.clone(), refresh.clone(), Rc::downgrade(slots));
        move |action| {
            if let Some(slots) = slots.upgrade() {
                act(&state, &refresh, &slots, action.as_str());
            }
        }
    });
    window.on_close_window({
        let ended = ended.clone();
        move || ended.accept()
    });
    // (its max size, run time and custom time windows are modal children)
    ended.modal_child({
        let slots = Rc::downgrade(slots);
        move || {
            let Some(slots) = slots.upgrade() else {
                return false;
            };
            let slot = slots.borrow();
            slot.max_size
                .as_ref()
                .is_some_and(|w| w.window().is_visible())
                || slot
                    .runtime
                    .as_ref()
                    .is_some_and(|w| w.window().is_visible())
                || slot
                    .custom
                    .as_ref()
                    .is_some_and(|w| w.window().is_visible())
        }
    });
    // (and "manage granularity", a `DialogNullipotent` it opens)
    ended.modal_child({
        let slots = Rc::downgrade(slots);
        move || {
            slots.upgrade().is_some_and(|slots| {
                crate::granularity_window::is_open(&slots.borrow().granularity)
            })
        }
    });
    // (whatever ends it, through the dialog helper)
    ended.on_closed({
        let slots = Rc::downgrade(slots);
        move || {
            if let Some(slots) = slots.upgrade() {
                close(&slots);
            }
        }
    });
    show(&window, &state.borrow());
    window.show()?;
    OPENED.with(|w| *w.borrow_mut() = window.as_weak());
    slots.borrow_mut().dialog = Some(ended);
    slots.borrow_mut().window = Some(window);
    Ok(())
}

fn close(slots: &Slots) {
    let (max_size, runtime, custom, window, granularity) = {
        let mut slot = slots.borrow_mut();
        slot.dialog = None;
        (
            slot.max_size.take(),
            slot.runtime.take(),
            slot.custom.take(),
            slot.window.take(),
            slot.granularity.clone(),
        )
    };
    // (its children cancelled with it, through their helpers)
    if let Some(w) = max_size {
        w.invoke_cancel();
    }
    if let Some(w) = runtime {
        let _ = w.hide();
    }
    if let Some(w) = custom {
        w.invoke_cancel();
    }
    crate::granularity_window::close(&granularity);
    if let Some(w) = window {
        let _ = w.hide();
    }
}

#[allow(clippy::too_many_lines)]
fn act(state: &Rc<RefCell<State>>, refresh: &Rc<dyn Fn()>, slots: &Slots, action: &str) {
    match action {
        "add" => {
            let Some(path) = crate::pick(crate::Pick::Folder, model::PICK_LOCATION)
                .into_iter()
                .next()
            else {
                return;
            };
            let mut s = state.borrow_mut();
            if let Some(l) = s.review.locations.iter().find(|l| l.path == path) {
                if l.thumbnail_override {
                    warn(slots, model::IS_THUMBNAIL_LOCATION);
                    return;
                }
                if l.weight > 0 {
                    warn(slots, model::ALREADY_ENTERED);
                    return;
                }
            }
            s.write(move |conn| storage::add_location(conn, &path));
        }
        "increase" | "decrease" => {
            let mut s = state.borrow_mut();
            let Some(l) = s.selected().cloned() else {
                return;
            };
            if action == "increase" {
                let path = l.path.clone();
                if l.weight == 0 {
                    s.write(move |conn| storage::add_location(conn, &path));
                } else {
                    s.write(move |conn| storage::adjust_weight(conn, &path, 1));
                }
            } else if l.weight > 1 {
                let path = l.path.clone();
                s.write(move |conn| storage::adjust_weight(conn, &path, -1));
            } else {
                drop(s);
                return remove(state, refresh, slots, &l);
            }
        }
        "remove" => {
            let l = state.borrow().selected().cloned();
            if let Some(l) = l {
                return remove(state, refresh, slots, &l);
            }
        }
        "max" => {
            let l = {
                let s = state.borrow();
                if !model::buttons(&s.review, s.selected())[2] {
                    return;
                }
                s.selected().cloned()
            };
            let Some(l) = l else {
                return;
            };
            let Ok(window) = crate::app_title::new::<crate::LocationMaxSizeWindow>() else {
                return;
            };
            // (an ordinary dialog: kept by `regular_dialog` when applied)
            let ended = crate::dialog::Dialog::new(&window);
            window.set_window_title(model::MAX_SIZE_TITLE.into());
            window.set_message(model::MAX_SIZE_MESSAGE.into());
            let (amount, unit) = split_bytes(l.max_bytes.unwrap_or(model::MAX_SIZE_DEFAULT));
            window.set_no_limit(l.max_bytes.is_none());
            window.set_amount(amount);
            window.set_unit(unit);
            window.on_apply({
                let weak = window.as_weak();
                let (state, refresh) = (state.clone(), refresh.clone());
                let path = l.path.clone();
                let ended = ended.clone();
                move || {
                    let Some(w) = weak.upgrade() else {
                        return;
                    };
                    let max = (!w.get_no_limit()).then(|| {
                        i64::from(w.get_amount())
                            * 1024_i64.pow(u32::try_from(w.get_unit()).unwrap_or(0))
                    });
                    ended.accept();
                    let path = path.clone();
                    state
                        .borrow_mut()
                        .write(move |conn| storage::set_max_bytes(conn, &path, max));
                    refresh();
                }
            });
            window.on_cancel(move || {
                ended.cancel();
            });
            if window.show().is_ok() {
                MAX_SIZE.with(|w| *w.borrow_mut() = window.as_weak());
                slots.borrow_mut().max_size = Some(window);
            }
        }
        "set thumbnails" => {
            let Some(path) = crate::pick(crate::Pick::Folder, model::PICK_THUMBNAILS)
                .into_iter()
                .next()
            else {
                return;
            };
            let mut s = state.borrow_mut();
            if s.review
                .locations
                .iter()
                .any(|l| l.path == path && l.weight > 0)
            {
                warn(slots, model::IS_FILE_LOCATION);
                return;
            }
            s.write(move |conn| storage::set_thumbnail_override(conn, Some(&path)));
        }
        "clear thumbnails" => {
            let (state, refresh) = (state.clone(), refresh.clone());
            ask(slots, model::CLEAR_THUMBNAILS, move || {
                state
                    .borrow_mut()
                    .write(|conn| storage::set_thumbnail_override(conn, None));
                refresh();
            });
            return;
        }
        "rebalance" => return rebalance(state, slots),
        "granularity" => {
            let store = state.borrow().store.clone();
            let granularity = slots.borrow().granularity.clone();
            let changed: Rc<dyn Fn()> = {
                let (state, refresh) = (state.clone(), refresh.clone());
                Rc::new(move || {
                    state.borrow_mut().reload();
                    refresh();
                })
            };
            crate::granularity_window::open(&store, &granularity, &changed);
            return;
        }
        _ => {}
    }
    refresh();
}

/// A size as the bytes control shows it: an amount and its unit.
fn split_bytes(bytes: i64) -> (i32, i32) {
    let mut unit = 0;
    let mut amount = bytes;
    while unit < 4 && amount >= 1024 && amount % 1024 == 0 {
        amount /= 1024;
        unit += 1;
    }
    (i32::try_from(amount).unwrap_or(i32::MAX), unit)
}

/// "remove location" (`_RemoveBaseLocation`): warned or asked first.
fn remove(
    state: &Rc<RefCell<State>>,
    refresh: &Rc<dyn Fn()>,
    slots: &Slots,
    l: &storage::Location,
) {
    let weighted = state
        .borrow()
        .review
        .locations
        .iter()
        .filter(|l| l.weight > 0)
        .count();
    if l.weight == 0 {
        warn(slots, model::SELECT_WITH_WEIGHT);
        return;
    }
    if weighted == 1 {
        warn(slots, model::CANNOT_EMPTY_ALL);
        return;
    }
    let question = model::remove_question(l.path.is_dir(), l.files_share > 0.0);
    let (state, refresh, path) = (state.clone(), refresh.clone(), l.path.clone());
    ask(slots, question, move || {
        let path = path.clone();
        state
            .borrow_mut()
            .write(move |conn| storage::remove_location(conn, &path));
        refresh();
    });
}

/// "move files now" (`_Rebalance`): every location must be there; then a
/// run time is chosen and the folders move on a worker with a cancellable
/// "rebalancing files" popup.
fn rebalance(state: &Rc<RefCell<State>>, slots: &Slots) {
    let missing = {
        let s = state.borrow();
        s.order()
            .into_iter()
            .map(|i| &s.review.locations[i])
            .find(|l| !l.path.exists())
            .map(|l| {
                // (a thumbnail location is made with weight 1)
                let weight = if l.weight == 0 { 1 } else { l.weight };
                model::location_repr(&l.path.display().to_string(), weight, l.max_bytes)
            })
    };
    if let Some(path) = missing {
        warn(slots, &model::missing_path_warning(&path));
        return;
    }
    // (the question is kept in the slots: it holds them weakly)
    let (state_after, slots_after) = (state.clone(), Rc::downgrade(slots));
    let chooser = crate::choice_buttons::open(
        &crate::choice_buttons::Ask {
            title: "Are you sure?",
            message: model::RUNTIME_QUESTION,
            choices: model::RUNTIMES
                .iter()
                .map(|(l, _)| (*l).to_owned())
                .collect(),
            no_label: "forget it",
        },
        move |choice| {
            let (Some(i), Some(slots_after)) = (choice, slots_after.upgrade()) else {
                return;
            };
            match model::RUNTIMES.get(i).map(|(_, s)| *s) {
                Some(Some(-1)) => custom_runtime(&state_after, &slots_after),
                Some(seconds) => start(&state_after, &slots_after, seconds),
                None => {}
            }
        },
    );
    if let Ok(chooser) = chooser {
        if let Some(chooser) = &chooser {
            RUNTIME.with(|w| *w.borrow_mut() = chooser.as_weak());
        }
        slots.borrow_mut().runtime = chooser;
    }
}

/// "run for custom time": minutes, from two hours.
fn custom_runtime(state: &Rc<RefCell<State>>, slots: &Slots) {
    let Ok(window) = crate::app_title::new::<crate::EditValueWindow>() else {
        return;
    };
    // (an ordinary dialog: kept by `regular_dialog` when applied)
    let ended = crate::dialog::Dialog::new(&window);
    window.set_window_title("set time to run (minutes)".into());
    window.set_minimum(1);
    window.set_value(120);
    window.on_apply({
        let weak = window.as_weak();
        // (it is kept in the slots: it holds them weakly)
        let (state, slots) = (state.clone(), Rc::downgrade(slots));
        let ended = ended.clone();
        move || {
            if let (Some(w), Some(slots)) = (weak.upgrade(), slots.upgrade()) {
                let minutes = i64::from(w.get_value());
                ended.accept();
                start(&state, &slots, Some(minutes * 60));
            }
        }
    });
    window.on_cancel(move || {
        ended.cancel();
    });
    if window.show().is_ok() {
        CUSTOM.with(|w| *w.borrow_mut() = window.as_weak());
        slots.borrow_mut().custom = Some(window);
    }
}

#[allow(clippy::cast_precision_loss)] // (seconds)
fn start(state: &Rc<RefCell<State>>, slots: &Slots, seconds: Option<i64>) {
    let (store, ask) = {
        let state = state.borrow();
        (state.store.clone(), state.ask.clone())
    };
    let clock = scripted_clock();
    let stop_at = seconds.map(|s| now(clock.as_ref()) + s);
    let mut watch = WATCH.with(|w| w.borrow_mut().take());
    let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let job_ended = ended.clone();
    let job_store = store.clone();
    std::thread::spawn(move || {
        let store = job_store;
        let mut job = Job::new(false, true, now(clock.as_ref()) as f64);
        job.status_title = Some(model::REBALANCE_TITLE.into());
        let key = job.key;
        let at = now(clock.as_ref());
        let _ = store.write(move |ctx| popups::add(ctx.conn(), &job, at));
        let mut say = |text: String| {
            let at = now(clock.as_ref());
            let shown = text.clone();
            let _ = store.write(move |ctx| {
                popups::update(ctx.conn(), &key, at, |job| job.status_text_1 = Some(text))
                    .map(|_| ())
            });
            if let Some(watch) = watch.as_mut() {
                watch(&shown);
            }
        };
        // (cancelled from its popup, or its stop time passed, as `JobStatus.IsCancelled` asks)
        let cancelled = || {
            let at = now(clock.as_ref());
            let from_popup = store
                .read(|conn| popups::get(conn, &key, at))
                .ok()
                .flatten()
                .is_some_and(|job| job.cancelled);
            from_popup || stop_at.is_some_and(|t| now(clock.as_ref()) > t)
        };
        let result = storage::rebalance(&store, &mut say, &cancelled);
        let text = match result {
            Ok(_) => model::REBALANCE_DONE.to_owned(),
            Err(e) => format!("could not move the files: {e}"),
        };
        let at = now(clock.as_ref());
        let failed = text != model::REBALANCE_DONE;
        let shown = text.clone();
        let _ = store.write(move |ctx| {
            popups::update(ctx.conn(), &key, at, |job| {
                job.status_text_1 = Some(text);
                if failed {
                    job.finish();
                } else {
                    job.finish_and_dismiss(None, at);
                }
            })
            .map(|_| ())
        });
        job_ended.store(true, std::sync::atomic::Ordering::Release);
        if let Some(watch) = watch.as_mut() {
            watch(&shown);
        }
    });
    // (the reference's `_OKParent` once the job is started, keeping its
    // frame as an OK; the popup shows the rest)
    let dialog = slots.borrow().dialog.clone();
    match dialog {
        Some(dialog) => dialog.accept(),
        None => close(slots),
    }
    // ... and opens it again once the job is done (`DoFileStorageRebalance`)
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(250),
        {
            let slots = Rc::downgrade(slots);
            move || {
                if !ended.load(std::sync::atomic::Ordering::Acquire) {
                    return;
                }
                let Some(slots) = slots.upgrade() else {
                    return;
                };
                if let Some(timer) = slots.borrow_mut().job.take() {
                    timer.stop();
                }
                if let Err(e) = open(&store, ask.clone(), &slots) {
                    eprintln!("could not open the locations window again: {e}");
                }
            }
        },
    );
    slots.borrow_mut().job = Some(timer);
}
