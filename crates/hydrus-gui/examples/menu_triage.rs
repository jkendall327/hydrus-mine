//! Generate the offline review catalogue from native menu builders. Only uses
//! synthetic state and a temporary copy of the reference's basic fixture.
use std::collections::HashSet;
use std::fmt::Debug;
use std::sync::Arc;

use anyhow::Result;
use hydrus_core::media_viewer::{AudioSettings, InfoLineSettings, SlideshowSettings};
use hydrus_core::pages::PageKey;
use hydrus_core::search::context::{FileSearchContext, LocationContext, TagContext};
use hydrus_core::tag_presentation::TagDisplayType;
use hydrus_core::{HashId, ServiceKey, Tag};
use hydrus_gui::{Pages, slideshow::Slideshow, thumbnail_menu as grid, viewer_menu as viewer};
use hydrus_gui_model::{
    active_predicates as active, domains, favourites, file_log, file_relationships, importer_menu,
    main_menu, regex_favourites, search_log, selection_tags, tab_context, write_tag_menu,
};
use hydrus_search::Predicate;
use hydrus_store::Store;
use hydrus_store::queues::SeedStatus;
use serde_json::{Value, json};

#[derive(Default)]
struct Catalogue {
    rows: Vec<Value>,
    paths: HashSet<Vec<String>>,
}

impl Catalogue {
    fn leaf(&mut self, parent: &[String], label: &str, kind: &str, action: &dyn Debug) {
        // Keep a single representative entry for variable values. Don't make
        // the reviewer decide about each fixture URL, hash or local timestamp.
        let debug = format!("{action:?}");
        let command = debug.split(['(', ' ', '{']).next().unwrap_or_default();
        let label = match command {
            "AppendSessionBackup" => "backup timestamp",
            "CopyHash" | "CopyHashes" => label.split(" (").next().unwrap_or(label),
            "OpenUrls" | "CopyUrls" if label.starts_with("https://") => "file URL",
            "UrlPage" if label.contains("https://") => "files with this URL",
            _ => label,
        };
        let mut path = parent.to_vec();
        path.push(label.to_owned());
        if self.paths.insert(path.clone()) {
            self.rows
                .push(json!({"path":path, "kind":kind, "command":command}));
        }
    }

    fn main_entries(&mut self, parent: &mut Vec<String>, entries: &[main_menu::Entry]) {
        use main_menu::Entry;
        for entry in entries {
            match entry {
                Entry::Separator => (),
                Entry::Menu { label, entries, .. } => {
                    parent.push(main_menu::title(label));
                    self.main_entries(parent, entries);
                    parent.pop();
                }
                Entry::Item {
                    label,
                    command: Some(command),
                    ..
                } => self.leaf(parent, label, "Action", command),
                Entry::Check {
                    label,
                    command: Some(command),
                    ..
                } => self.leaf(parent, label, "Toggle", command),
                _ => self.leaf(parent, entry.label(), "Unavailable", &None::<()>),
            }
        }
    }

    fn media(&mut self, parent: &mut Vec<String>, entries: &[grid::Entry]) {
        use grid::Entry;
        for entry in entries {
            match entry {
                Entry::Menu(label, entries) => {
                    parent.push(label.clone());
                    self.media(parent, entries);
                    parent.pop();
                }
                Entry::Item(label, action) => self.leaf(parent, label, "Action", action),
                Entry::Check(label, action, _) => self.leaf(parent, label, "Toggle", action),
                Entry::Label(_) | Entry::Separator => (),
            }
        }
    }

    fn downloader(
        &mut self,
        parent: &mut Vec<String>,
        entries: &[file_log::Entry<importer_menu::Action>],
    ) {
        use file_log::Entry;
        for entry in entries {
            match entry {
                Entry::Menu(label, entries) => {
                    parent.push(label.clone());
                    self.downloader(parent, entries);
                    parent.pop();
                }
                Entry::Item(label, action) => self.leaf(parent, label, "Action", action),
                Entry::Label(_) | Entry::Separator => (),
            }
        }
    }

    fn tags(&mut self, parent: &mut Vec<String>, entries: &[write_tag_menu::Entry]) {
        use write_tag_menu::Entry;
        for entry in entries {
            match entry {
                Entry::Menu(label, entries) => {
                    parent.push(label.clone());
                    self.tags(parent, entries);
                    parent.pop();
                }
                Entry::Item(label, action) => self.leaf(parent, label, "Action", action),
                Entry::Check(label, action, _) => self.leaf(parent, label, "Toggle", action),
                Entry::Separator => (),
            }
        }
    }
}

fn menubar(store: &Store, catalogue: &mut Catalogue) -> Result<()> {
    let history = vec![(
        Predicate::Namespace {
            namespace: "creator".into(),
            inclusive: true,
        },
        "example search".into(),
    )];
    let facts = main_menu::Facts {
        advanced: true,
        tray_available: true,
        palette_lists_hidden: true,
        now: 0,
        pending: Some(vec![main_menu::Pending {
            service: ServiceKey::new([1; 32]),
            name: "repository".into(),
            count: 1,
            to_go: "pending upload".into(),
        }]),
        import_folders: vec!["import folder".into(), "import folder".into()],
        export_folders: vec!["export folder".into(), "export folder".into()],
        sessions: vec!["saved session".into()],
        session_backups: vec![("saved session".into(), vec![0])],
        page_count: 3,
        session_weight: 3,
        history: Some(vec![(PageKey([0; 32]), "recent page".into())]),
        closed_pages: vec!["closed page".into()],
        search_added: history.clone(),
        search_removed: history,
        undo: Some("undo last change".into()),
        redo: Some("redo last change".into()),
        ..main_menu::Facts::from_store(store)?
    };
    let mut menus = main_menu::menubar(&facts);
    // Keep the section name independent of the pending count.
    for menu in &mut menus {
        if let main_menu::Entry::Menu { label, .. } = menu
            && label.starts_with("pending (")
        {
            *label = "pending".into();
        }
    }
    catalogue.main_entries(&mut vec![], &menus);
    for row in &mut catalogue.rows {
        row["bar"] = json!(true);
    }
    Ok(())
}

fn downloads(catalogue: &mut Catalogue) {
    use SeedStatus::{
        Deleted, Error, Skipped, SuccessfulAndNew, SuccessfulButRedundant, Unknown, Vetoed,
    };
    let counts = [
        Deleted,
        Error,
        Skipped,
        SuccessfulAndNew,
        SuccessfulButRedundant,
        Unknown,
        Vetoed,
    ]
    .map(|s| (s, 1));
    let single = importer_menu::Single {
        files: file_log::LogFacts {
            counts: counts.into(),
            len: counts.len(),
            urls: true,
        },
        searches: search_log::LogFacts {
            counts: counts.into(),
            len: counts.len(),
            last_failed: true,
            can_generate_more_pages: true,
            read_only: false,
        },
        presentation: None,
    };
    let mut selected = importer_menu::Selected {
        count: 1,
        single: Some(single),
        any_failed: true,
        any_ignored: true,
    };
    catalogue.downloader(
        &mut vec!["gallery downloader".into()],
        &importer_menu::gallery_menu(&selected),
    );
    selected
        .single
        .as_mut()
        .unwrap()
        .searches
        .can_generate_more_pages = false;
    catalogue.downloader(
        &mut vec!["watcher".into()],
        &importer_menu::watcher_menu(&selected),
    );
}

fn media(store: &Store, catalogue: &mut Catalogue) -> Result<()> {
    let fixture = hydrus_testkit::fixture_json("thumbnail_menu.json");
    let mut files = Vec::<HashId>::new();
    for h in fixture["pages"][0]["files"].as_array().unwrap() {
        let hash = h.as_str().unwrap().parse()?;
        files.push(
            store
                .read(|c| hydrus_store::master::hash_id(c, &hash))?
                .unwrap(),
        );
    }
    let facts = grid::facts(store, &files);
    let focus = files[0];
    let chosen = &files[..2];
    let selected = chosen.iter().copied().collect();
    let mut entries = grid::menu(
        &store.snapshot().services,
        &facts,
        &selected,
        None,
        Some(grid::urls_menu(&grid::url_facts(
            store,
            Some(focus),
            chosen,
        ))),
        grid::open_menu(store, Some(focus), chosen.len()),
        Some(grid::share_menu(store, &facts, Some(focus), chosen)),
        grid::rearrange_menu(&files, &selected, Some(focus)),
        Some(1),
    );
    let info = file_relationships::Info {
        is_king: false,
        in_group: true,
        duplicates: 1,
        alternates: 1,
        false_positives: 1,
        potentials: 1,
    };
    grid::add_relationships(
        &mut entries,
        grid::relationships_entry(&file_relationships::menu(
            &info,
            None,
            true,
            chosen.len(),
            true,
        )),
    );
    catalogue.media(&mut vec!["thumbnails".into()], &entries);
    let state = viewer::ViewerState {
        zoom: Some(viewer::ZoomState {
            current: 1.0,
            canvas: 0.5,
            at_max: false,
        }),
        fullscreen: false,
        audio: AudioSettings::default(),
        forced_mute: None,
        player: viewer::Player::Mpv,
        slideshow: Slideshow::new(&SlideshowSettings::default()),
        slideshow_settings: SlideshowSettings::default(),
    };
    let entries = viewer::viewer_menu(
        store,
        focus,
        &state,
        &InfoLineSettings::default(),
        1_790_857_043_000,
    );
    catalogue.media(&mut vec!["media viewer".into()], &entries);
    Ok(())
}

fn tag_menus(store: &Store, catalogue: &mut Catalogue) {
    let mut tags = selection_tags::SelectionTags::default();
    let tag = "creator:example";
    tags.set_rows(&[(tag.into(), tag.into())]);
    tags.select_tags(&[tag.into()]);
    let place = selection_tags::Place {
        counts: true,
        search: Some(&[]),
        select: true,
        display: TagDisplayType::SelectionList,
        decorators: true,
        advanced: true,
        location: LocationContext::default(),
        tags: TagContext::default(),
    };
    let text = hydrus_search::TextContext::default();
    catalogue.tags(
        &mut vec!["selection tags".into()],
        &tags.menu(store, &place, &text),
    );
    let selected = [tag, "creator:another"].map(|t| Predicate::Tag {
        tag: Tag::from_clean(t),
        inclusive: true,
    });
    let mut own: Vec<_> = active::routes::menu(&selected, &selected, &text)
        .into_iter()
        .map(|(r, l)| active::menu::Own::Route(r, l))
        .collect();
    own.extend(
        active::menu(&selected, &selected, &text, Some(&selected))
            .into_iter()
            .map(|(c, l)| active::menu::Own::Search(c, l)),
    );
    catalogue.tags(
        &mut vec!["search predicates".into()],
        &active::menu::context_menu(store, &selected, &own),
    );
}

fn search_menus(store: &Store, catalogue: &mut Catalogue) {
    let snapshot = store.snapshot();
    let files = domains::location_menu(&snapshot.services, true, &LocationContext::default());
    let tags = domains::tag_menu(&snapshot.services, &TagContext::default());
    catalogue.main_entries(&mut vec!["file domains".into()], &domains::entries(files));
    catalogue.main_entries(&mut vec!["tag domains".into()], &domains::entries(tags));
    let saved = hydrus_core::pages::FavouriteSearch {
        folder: None,
        name: "saved search".into(),
        search: FileSearchContext::default(),
        synchronised: true,
        sort: None,
        collect: None,
    };
    catalogue.main_entries(
        &mut vec!["favourite searches".into()],
        &favourites::menu(&[saved]),
    );
    let regex = regex_favourites::RegexFavourites(vec![(".*".into(), "saved regex".into())]);
    catalogue.main_entries(
        &mut vec!["regex favourites".into()],
        &regex_favourites::menu(&regex).0,
    );
}

fn main() -> Result<()> {
    let fixture = hydrus_testkit::legacy_fixture("basic");
    let tmp = tempfile::tempdir()?;
    hydrus_store::import::import_legacy(
        fixture.path(),
        &tmp.path().join(hydrus_store::store::DB_FILE_NAME),
    )?;
    let store = Store::open(tmp.path())?;
    let mut catalogue = Catalogue::default();
    menubar(&store, &mut catalogue)?;
    let mut pages = Pages::open(Arc::clone(&store))?;
    for _ in 0..5 {
        pages.new_search_page();
    }
    pages.select(0, 2);
    catalogue.main_entries(&mut vec!["page tabs".into()], &pages.tab_menu(0, 2));
    catalogue.main_entries(
        &mut vec!["page tabs".into()],
        &tab_context::session_entries(
            None,
            Some((PageKey([0; 32]), "notebook")),
            &["saved session".into()],
        ),
    );
    catalogue.main_entries(&mut vec!["tab bar".into()], &pages.tab_space_menu(0));
    media(&store, &mut catalogue)?;
    search_menus(&store, &mut catalogue);
    tag_menus(&store, &mut catalogue);
    downloads(&mut catalogue);
    println!("// Generated by crates/hydrus-gui/examples/menu_triage.rs\nconst menuEntries = [");
    for row in catalogue.rows {
        println!("  {row},");
    }
    println!("];");
    Ok(())
}
