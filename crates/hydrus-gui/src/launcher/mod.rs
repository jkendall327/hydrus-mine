//! Start without a path, then hand off to the usual password and recovery flow.
mod migration;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use hydrus_gui::client_store::open_store;
use hydrus_gui_ui::LauncherWindow;
use hydrus_store::{Store, store::DB_FILE_NAME};
use slint::{CloseRequestResponse, ComponentHandle, Timer, TimerMode};

type Opened = (Arc<Store>, fs::File);

fn recent_path() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|p| p.join(".config")))
        .map(|p| p.join("hydrus-rs/last-library"))
}

fn remember(dir: &Path) {
    if let Some(file) = recent_path()
        && let Some(parent) = file.parent()
        && let Some(text) = dir.to_str()
        && fs::create_dir_all(parent).is_ok()
    {
        let _ = fs::write(file, text);
    }
}

pub(super) fn choose() -> Result<Option<Opened>> {
    let opened = Rc::new(RefCell::new(None));
    let result = opened.clone();
    let window = launcher(
        |title| rfd::FileDialog::new().set_title(title).pick_folder(),
        move |dir| {
            let store = open_store(dir)?;
            remember(dir);
            *result.borrow_mut() = Some(store);
            Ok(())
        },
        remember,
    )?;
    if let Some(path) = recent_path().and_then(|p| fs::read_to_string(p).ok())
        && Path::new(&path).join(DB_FILE_NAME).is_file()
    {
        window.set_recent(path.into());
    }
    window.run()?;
    Ok(opened.take())
}

fn error(window: &LauncherWindow, e: &anyhow::Error) {
    window.set_failed(true);
    window.set_status(format!("{e:#}").into());
}

fn select(window: &LauncherWindow, source: &Path, parent: &Path) -> Result<()> {
    let dest = migration::destination(parent, source)?;
    let path = |p: &Path| {
        p.to_str()
            .map(slint::SharedString::from)
            .context("Choose a UTF-8 path.")
    };
    window.set_source(path(source)?);
    window.set_destination(path(&dest)?);
    window.set_status("".into());
    window.set_failed(false);
    Ok(())
}

fn launcher(
    pick: impl Fn(&str) -> Option<PathBuf> + 'static,
    open: impl Fn(&Path) -> Result<()> + 'static,
    remember_new: fn(&Path),
) -> Result<LauncherWindow> {
    let window = LauncherWindow::new()?;
    let pick = Rc::new(pick);
    let weak = window.as_weak();
    window.window().on_close_requested(move || {
        if weak.upgrade().is_some_and(|w| w.get_busy()) {
            CloseRequestResponse::KeepWindowShown
        } else {
            CloseRequestResponse::HideWindow
        }
    });
    let choose = pick.clone();
    let weak = window.as_weak();
    window.on_choose_install(move || {
        let Some(w) = weak.upgrade() else { return };
        let Some(folder) = choose("Choose a Hydrus installation or database") else {
            return;
        };
        w.set_source("".into());
        w.set_destination("".into());
        let result = migration::database(&folder).and_then(|source| {
            // Selecting the usual db subfolder should give the same sibling
            // suggestion as selecting the installation itself.
            let installation = if source.ends_with("db") {
                source.parent().unwrap_or(&source)
            } else {
                &source
            };
            let parent = installation
                .parent()
                .or_else(|| source.parent())
                .context("Choose a database folder.")?;
            select(&w, &source, parent)
        });
        if let Err(e) = result {
            error(&w, &e);
        }
    });
    let choose = pick.clone();
    let weak = window.as_weak();
    window.on_choose_parent(move || {
        if let Some(w) = weak.upgrade()
            && let Some(parent) = choose("Create the new library in…")
            && let Err(e) = select(&w, Path::new(w.get_source().as_str()), &parent)
        {
            error(&w, &e);
        }
    });
    let enter = Rc::new(move |w: &LauncherWindow, dir: &Path| {
        let result = (|| {
            ensure!(
                dir.join(DB_FILE_NAME).is_file(),
                "Choose a hydrus-rs library containing {DB_FILE_NAME}."
            );
            open(dir)?;
            w.hide()?;
            Ok(())
        })();
        if let Err(e) = result {
            error(w, &e);
        }
    });
    let existing = enter.clone();
    let weak = window.as_weak();
    window.on_choose_store(move || {
        if let Some(w) = weak.upgrade()
            && let Some(dir) = pick("Open an existing hydrus-rs library")
        {
            existing(&w, &dir);
        }
    });
    let weak = window.as_weak();
    window.on_open_store(move || {
        if let Some(w) = weak.upgrade() {
            let path = if w.get_finished() {
                w.get_destination()
            } else {
                w.get_recent()
            };
            enter(&w, Path::new(path.as_str()));
        }
    });
    let weak = window.as_weak();
    let timer = Rc::new(Timer::default());
    window.on_migrate(move || {
        if let Some(w) = weak.upgrade()
            && !w.get_busy()
            && !w.get_finished()
        {
            migrate(&w, &timer, remember_new);
        }
    });
    Ok(window)
}

fn migrate(window: &LauncherWindow, timer: &Rc<Timer>, remember_new: fn(&Path)) {
    let source = PathBuf::from(window.get_source().as_str());
    let dest = PathBuf::from(window.get_destination().as_str());
    window.set_busy(true);
    window.set_failed(false);
    window.set_status("Starting migration…".into());
    let (send, receive) = std::sync::mpsc::channel();
    let job = std::thread::Builder::new()
        .name("migration".into())
        .spawn(move || {
            migration::migrate(&source, &dest, |stage| {
                let _ = send.send(stage.to_owned());
            })
        });
    let mut job = match job {
        Ok(job) => Some(job),
        Err(e) => {
            window.set_busy(false);
            return error(window, &e.into());
        }
    };
    let weak = window.as_weak();
    let ticking = Rc::downgrade(timer);
    timer.start(TimerMode::Repeated, Duration::from_millis(100), move || {
        let Some(w) = weak.upgrade() else { return };
        if let Some(stage) = receive.try_iter().last() {
            w.set_status(stage.into());
        }
        if job
            .as_ref()
            .is_some_and(std::thread::JoinHandle::is_finished)
        {
            if let Some(timer) = ticking.upgrade() {
                timer.stop();
            }
            let result = job
                .take()
                .expect("finished job")
                .join()
                .unwrap_or_else(|_| {
                    Err(anyhow::anyhow!(
                        "The migration worker stopped unexpectedly."
                    ))
                });
            w.set_busy(false);
            match result {
                Ok(summary) => {
                    remember_new(Path::new(w.get_destination().as_str()));
                    w.set_status(summary.into());
                    w.set_finished(true);
                }
                Err(e) => error(&w, &e),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use hydrus_gui::headless;

    #[test]
    fn migrate_from_install_and_open_only_after_confirmation() {
        let _windows = headless::init();
        let root = tempfile::tempdir().unwrap();
        let install = root.path().join("Hydrus Network #1");
        fs::create_dir(&install).unwrap();
        let db = install.join("db");
        let fixture = hydrus_testkit::legacy_fixture("basic");
        fs::rename(fixture.path(), &db).unwrap();
        let original = fs::read(db.join("client.db")).unwrap();
        fs::create_dir(db.join("static")).unwrap();
        fs::write(db.join("static/custom.png"), b"icon").unwrap();
        assert_eq!(migration::database(&db).unwrap(), db);
        let opened = Rc::new(RefCell::new(None));
        let got = opened.clone();
        let w = launcher(
            move |_| Some(install.clone()),
            move |dir| {
                *got.borrow_mut() = Some(open_store(dir)?);
                Ok(())
            },
            |_| {},
        )
        .unwrap();
        w.show().unwrap();
        w.invoke_choose_install();
        assert_eq!(Path::new(w.get_source().as_str()), db);
        let dest = root.path().join("hydrus-rs");
        assert!(!dest.exists());
        w.invoke_migrate();
        assert!(w.get_busy());
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        while w.get_busy() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
            headless::advance_time(Duration::from_millis(125));
        }
        assert!(w.get_finished(), "{}", w.get_status());
        assert!(opened.borrow().is_none());
        assert_eq!(fs::read(db.join("client.db")).unwrap(), original);
        assert!(!db.join("client.db-wal").exists());
        assert_eq!(fs::read(dest.join("static/custom.png")).unwrap(), b"icon");
        let picture =
            "client_files/f03/03d67e1677d7723a590c345fb438c585cc818ffdad77cd8f2824f8c9e85e276b.png";
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(
                db.join(picture).metadata().unwrap().ino(),
                dest.join(picture).metadata().unwrap().ino()
            );
        }
        w.invoke_open_store();
        assert_eq!(opened.borrow().as_ref().unwrap().0.dir(), dest);
        fs::remove_file(dest.join(picture)).unwrap();
        assert!(db.join(picture).is_file());
    }

    #[test]
    fn invalid_or_busy_sources_and_destination_collisions_do_not_write() {
        let root = tempfile::tempdir().unwrap();
        let source = hydrus_testkit::legacy_fixture("basic");
        let db = source.path();
        assert!(migration::database(root.path()).is_err());
        assert!(migration::destination(&db.join("client_files"), db).is_err());
        let dest = root.path().join("hydrus-rs");
        fs::write(db.join("client.db-wal"), b"open").unwrap();
        assert!(migration::migrate(db, &dest, |_| {}).is_err());
        assert!(!dest.exists());
        fs::remove_file(db.join("client.db-wal")).unwrap();
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("keep"), b"existing").unwrap();
        assert!(migration::migrate(db, &dest, |_| {}).is_err());
        assert_eq!(fs::read(dest.join("keep")).unwrap(), b"existing");
        let next = migration::destination(root.path(), db).unwrap();
        assert_ne!(dest, next);
        fs::rename(db.join("client_files"), db.join("offline")).unwrap();
        assert!(migration::migrate(db, &next, |_| {}).is_err());
        assert!(!next.exists());
    }

    #[test]
    fn clean_rollback_journals_are_allowed_but_recovery_must_happen_in_hydrus() {
        let source = hydrus_testkit::legacy_fixture("basic");
        let db = source.path();
        let journal = db.join("client.master.db-journal");
        fs::write(&journal, []).unwrap();
        assert!(migration::database(db).is_ok());
        let mut pages = [1u8; 1024];
        pages[..28].fill(0);
        fs::write(&journal, pages).unwrap();
        assert!(migration::database(db).is_ok());
        pages[0] = 0xd9;
        fs::write(&journal, pages).unwrap();
        assert!(migration::database(db).is_err());
        assert_eq!(fs::read(journal).unwrap(), pages);
    }

    #[test]
    fn missing_original_prevents_publication_even_when_the_media_root_exists() {
        let root = tempfile::tempdir().unwrap();
        let source = hydrus_testkit::legacy_fixture("basic");
        let db = source.path();
        let dest = root.path().join("hydrus-rs");
        fs::rename(db.join("client_files/f03"), db.join("offline")).unwrap();
        let failure = migration::migrate(db, &dest, |_| {}).unwrap_err();
        assert!(
            failure.to_string().contains("Missing original"),
            "{failure:#}"
        );
        assert!(!dest.exists());
        assert!(db.join("offline").is_dir());
    }

    #[test]
    fn failed_linking_does_not_publish_a_library_pointing_at_the_source() {
        let root = tempfile::tempdir().unwrap();
        let source = hydrus_testkit::legacy_fixture("basic");
        let db = source.path();
        let dest = root.path().join("hydrus-rs");
        let bucket = db.join("client_files/f03");
        fs::rename(&bucket, db.join("original")).unwrap();
        fs::write(&bucket, b"not a folder").unwrap();
        let failure = migration::migrate(db, &dest, |_| {}).unwrap_err();
        assert!(failure.to_string().contains("Linking media"), "{failure:#}");
        assert!(!dest.exists());
        assert_eq!(fs::read(&bucket).unwrap(), b"not a folder");
    }

    #[test]
    fn cancelling_picker_and_selecting_a_non_store_create_nothing() {
        let _windows = headless::init();
        let empty = tempfile::tempdir().unwrap();
        let path = empty.path().to_owned();
        let w = launcher(
            move |title| title.starts_with("Open").then(|| path.clone()),
            |_| panic!("invalid selection"),
            |_| {},
        )
        .unwrap();
        w.invoke_choose_install();
        assert!(!w.get_failed());
        assert!(w.get_source().is_empty());
        w.invoke_choose_store();
        assert!(w.get_failed());
        assert_eq!(empty.path().read_dir().unwrap().count(), 0);
    }
}
