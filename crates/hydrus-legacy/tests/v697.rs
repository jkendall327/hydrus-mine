//! Databases the v697 reference has updated or written
//! (`oracle/make_v697_fixtures.py`): `v688_extended` is `basic` with cookies,
//! more external calls and a URL class with defaulted parameters, made by
//! v688; `v697_upgraded` is it booted by v697 (its real 688 -> 697 update);
//! `v697_resaved` is that with the changed objects saved again by v697. The
//! expectations (`v697.expected.json`) are what v697's own classes read from
//! each.

mod common;

use common::collect;
use hydrus_core::url::UrlClasses;
use hydrus_core::url::strings::StringProcessor;
use hydrus_legacy::objects::domain;
use hydrus_legacy::serialisable::{SerialisableObject, SerialisableType};
use hydrus_legacy::{LegacyDb, OpenOptions};
use serde_json::Value;
use tempfile::TempDir;

const FIXTURES: [&str; 3] = ["v688_extended", "v697_upgraded", "v697_resaved"];

fn open(name: &str) -> (TempDir, LegacyDb) {
    let dir = hydrus_testkit::legacy_fixture(name);
    let db = LegacyDb::open_with(
        dir.path(),
        OpenOptions {
            batch_size: 7,
            ..OpenOptions::default()
        },
    )
    .unwrap_or_else(|e| panic!("{name} opens: {e}"));
    (dir, db)
}

fn expected() -> Value {
    hydrus_testkit::fixture_json("legacy_db/v697.expected.json")
}

fn processor(json: &Value) -> StringProcessor {
    domain::string_processor(&SerialisableObject::from_tuple_str(&json.to_string()).unwrap())
        .unwrap()
}

#[test]
fn the_fixtures_hold_each_format_the_importer_must_read() {
    let expected = expected();
    let nested = |name: &str| -> Vec<(u64, u64)> {
        expected[name]["nested_versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p[0].as_u64().unwrap(), p[1].as_u64().unwrap()))
            .collect()
    };
    let session_versions = |name: &str| -> Vec<u64> {
        expected[name]["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["stored_version"].as_u64().unwrap())
            .collect()
    };
    assert_eq!(expected["v688_extended"]["db_version"], 688);
    assert_eq!(session_versions("v688_extended"), [2, 2]);
    // the update rewrites every session, but keeps the nested objects of the
    // executable manager and the URL classes at their v688 versions
    assert_eq!(expected["v697_upgraded"]["db_version"], 697);
    assert_eq!(session_versions("v697_upgraded"), [4, 4]);
    for old in [(156, 1), (157, 1), (127, 2)] {
        assert!(nested("v697_upgraded").contains(&old), "{old:?}");
    }
    assert_eq!(session_versions("v697_resaved"), [4, 4]);
    for new in [(156, 2), (157, 3), (127, 3)] {
        assert!(nested("v697_resaved").contains(&new), "{new:?}");
    }
    for old in [(156, 1), (157, 1), (127, 2)] {
        assert!(!nested("v697_resaved").contains(&old), "{old:?}");
    }
}

#[test]
fn readable_versions_are_v697s() {
    let expected = expected();
    let v688 = common::expected();
    let v688_versions: std::collections::HashMap<u64, Option<u64>> = v688["serialisable_types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t[0].as_u64().unwrap(), t[2].as_u64()))
        .collect();
    let mut raised = Vec::new();
    for entry in expected["serialisable_types"].as_array().unwrap() {
        let code = entry[0].as_u64().unwrap();
        let kind = SerialisableType(u16::try_from(code).unwrap());
        // (v697 renamed 37 and 156; the names stay v688's)
        assert!(kind.name().is_some(), "v697 type {code} is unknown");
        let (Some(v697), Some(Some(v688))) = (entry[2].as_u64(), v688_versions.get(&code)) else {
            continue;
        };
        assert_eq!(
            kind.readable_version().map(u64::from),
            Some(v697.max(*v688)),
            "{kind:?}"
        );
        if v697 > *v688 {
            raised.push(code);
        }
    }
    assert_eq!(raised, [96, 127, 156, 157]);
}

#[test]
fn every_reader_the_importer_uses_reads_each_fixture() {
    for name in FIXTURES {
        let (_dir, db) = open(name);
        let _snapshot = db.snapshot().unwrap();
        let services = db.services().unwrap();
        assert!(services.len() > 10, "{name}");
        assert!(db.client_options().unwrap().is_some(), "{name}");
        db.legacy_options().unwrap();
        assert!(db.client_api_manager().unwrap().is_some(), "{name}");
        assert!(db.tag_display_manager().unwrap().is_some(), "{name}");
        assert!(db.favourite_search_manager().unwrap().is_some(), "{name}");
        assert!(db.url_class_settings().unwrap().is_some(), "{name}");
        assert!(db.import_options_manager().unwrap().is_some(), "{name}");
        assert!(db.downloaders().unwrap().is_some(), "{name}");
        db.custom_headers().unwrap();
        db.logins().unwrap();
        db.bandwidth_manager().unwrap();
        for (tracker, decoded) in db.bandwidth_trackers().unwrap() {
            decoded.unwrap_or_else(|e| panic!("{name} tracker {tracker}: {e}"));
        }
        for session in db.gui_session_names().unwrap() {
            db.gui_session(&session)
                .unwrap_or_else(|e| panic!("{name} gui session {session}: {e}"));
        }
        assert_eq!(db.network_sessions().unwrap().len(), 2, "{name}");
        for (what, decoded) in db.subscriptions().unwrap() {
            decoded.unwrap_or_else(|e| panic!("{name} subscription {what}: {e}"));
        }
        for (what, decoded) in db.export_folders().unwrap() {
            decoded.unwrap_or_else(|e| panic!("{name} export folder {what}: {e}"));
        }
        for (what, decoded) in db.import_folders().unwrap() {
            decoded.unwrap_or_else(|e| panic!("{name} import folder {what}: {e}"));
        }
        for (what, decoded) in db.auto_resolution_rules().unwrap() {
            decoded.unwrap_or_else(|e| panic!("{name} rule {what}: {e}"));
        }
        collect(db.file_maintenance_jobs());
        db.file_storage().unwrap();
        // every stored object parses, and none is newer than this reads
        for object in db.json_dumps().unwrap() {
            object.parse().unwrap().check_not_future().unwrap();
        }
        for row in collect(db.json_dumps_named()) {
            row.parse().unwrap().check_not_future().unwrap();
        }
    }
}

#[test]
fn sessions_decode_to_what_v697_reads() {
    let expected = expected();
    for name in FIXTURES {
        let (_dir, db) = open(name);
        let mut sessions = db.network_sessions().unwrap();
        sessions.sort_by(|a, b| a.context_data.cmp(&b.context_data));
        let mut recorded: Vec<&Value> = expected[name]["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .collect();
        recorded.sort_by_key(|s| s["context_data"].as_str().unwrap().to_owned());
        assert_eq!(sessions.len(), recorded.len(), "{name}");
        for (session, recorded) in sessions.iter().zip(recorded) {
            assert_eq!(session.context_type, recorded["context_type"], "{name}");
            assert_eq!(
                session.context_data.as_deref(),
                recorded["context_data"].as_str(),
                "{name}"
            );
            // ( name, value, domain, path, expires ), in the jar's order; the
            // v697 client reading v688's pickled jar leaves out the expired
            // cookie, which the importer drops too
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let tuples: Vec<Value> = session
                .cookies
                .iter()
                .filter(|c| {
                    c.expires
                        .is_none_or(|e| u64::try_from(e).is_ok_and(|e| e > now))
                })
                .map(|c| serde_json::json!([c.name, c.value, c.domain, c.path, c.expires]))
                .collect();
            assert_eq!(
                Value::Array(tuples),
                recorded["cookie_tuples"],
                "{name} {:?}",
                session.context_data
            );
            if name == "v688_extended" {
                // (the pickled jar keeps what a tuple cannot)
                let pref = session.cookies.iter().find(|c| c.name == "pref");
                assert!(pref.is_none_or(|c| c.secure), "{name}");
                continue;
            }
            // a tuple's cookie is made as v697's `CreateCookie` makes it
            for (cookie, made) in session
                .cookies
                .iter()
                .zip(recorded["cookies"].as_array().unwrap())
            {
                assert_eq!(cookie.secure, made["secure"], "{name} {}", cookie.name);
                assert_eq!(
                    cookie.rest.is_empty(),
                    made["rest"].as_object().unwrap().is_empty()
                );
                assert_eq!(cookie.expires.is_none(), made["discard"], "{name}");
            }
        }
    }
    // the update's load dropped the expired cookie; the session cookie
    // (no expiry) and the one with no value are kept
    let (_dir, db) = open("v697_upgraded");
    let example = db
        .network_sessions()
        .unwrap()
        .into_iter()
        .find(|s| s.context_data.as_deref() == Some("example.com"))
        .unwrap();
    let names: Vec<_> = example.cookies.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["sid", "pref", "flag"]);
    assert_eq!(example.cookies[0].expires, None);
    assert_eq!(example.cookies[2].value, None);
}

#[test]
fn url_class_parameters_decode_to_what_v697_reads() {
    let expected = expected();
    for name in FIXTURES {
        let (_dir, db) = open(name);
        let settings = db.url_class_settings().unwrap().unwrap();
        let registry = UrlClasses::new(settings.clone());
        for recorded in expected[name]["url_classes"].as_array().unwrap() {
            let class = settings
                .url_classes
                .iter()
                .find(|c| c.name == recorded["name"].as_str().unwrap())
                .unwrap();
            let recorded_parameters = recorded["parameters"].as_array().unwrap();
            assert_eq!(class.parameters.len(), recorded_parameters.len(), "{name}");
            for (parameter, p) in class.parameters.iter().zip(recorded_parameters) {
                assert_eq!(parameter.name, p["name"].as_str().unwrap(), "{name}");
                assert_eq!(parameter.default.as_deref(), p["default"].as_str());
                assert_eq!(parameter.ephemeral, p["is_ephemeral"]);
                assert_eq!(
                    parameter.default_processor,
                    processor(&p["default_processor"]),
                    "{name} {}",
                    parameter.name
                );
            }
            for (key, normalised) in [("normalised", false), ("normalised_for_server", true)] {
                for (url, want) in recorded[key].as_object().unwrap() {
                    assert_eq!(
                        registry.normalise(url, normalised).unwrap(),
                        want.as_str().unwrap(),
                        "{name} {url}"
                    );
                }
            }
        }
    }
}

#[test]
fn url_class_parameter_upgrades_match_v697s() {
    let expected = expected();
    let mut seen = 0;
    for vector in expected["upgrade_vectors"].as_array().unwrap() {
        if vector["stored"][0] != 127 {
            continue;
        }
        let decode = |json: &Value| {
            domain::url_parameter(&SerialisableObject::from_tuple_str(&json.to_string()).unwrap())
                .unwrap()
        };
        assert_eq!(
            decode(&vector["stored"]),
            decode(&vector["upgraded"]),
            "{}",
            vector["name"]
        );
        seen += 1;
    }
    assert_eq!(seen, 3);
}

#[test]
fn tables_are_v688s_less_the_one_v690_dropped() {
    let expected = expected();
    let tables = |name: &str| -> std::collections::BTreeSet<String> {
        expected[name]["tables"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap().to_owned())
            .collect()
    };
    let gone: Vec<_> = tables("v688_extended")
        .difference(&tables("v697_upgraded"))
        .cloned()
        .collect();
    assert_eq!(gone, ["last_shutdown_work_time"]);
    assert!(tables("v697_upgraded").is_subset(&tables("v688_extended")));
    // (and nothing reads it: every reader ran above, and `tables.rs`
    // classifies it as maintenance bookkeeping)
    let (_dir, db) = open("v697_upgraded");
    assert!(
        !db.table_names("main")
            .unwrap()
            .contains(&"last_shutdown_work_time".to_owned())
    );
}
