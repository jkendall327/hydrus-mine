//! The executable manager of databases the v697 reference updated or wrote
//! (`oracle/make_v697_fixtures.py`), read as v697 reads it
//! (`v697.expected.json`) and brought to v688's form.

use hydrus_core::external_calls::{ActualCall, Callable, Parameter, Pipeline};
use hydrus_downloader_exchange::external_calls as exchange;
use hydrus_legacy::LegacyDb;
use hydrus_legacy::objects::domain;
use hydrus_legacy::serialisable::{SerialisableObject, SerialisableType};
use serde_json::{Value, json};

fn manager(fixture: &str) -> Vec<Callable> {
    let dir = hydrus_testkit::legacy_fixture(fixture);
    let db = LegacyDb::open(dir.path()).unwrap();
    let stored = db.json_dump(SerialisableType(155)).unwrap().unwrap();
    let tuple = format!("[155, {}, {}]", stored.version, stored.dump);
    exchange::decode_manager(&tuple).unwrap().calls
}

#[test]
fn v697_databases_executable_calls_read_as_v697_reads_them() {
    let expected = hydrus_testkit::fixture_json("legacy_db/v697.expected.json");
    for fixture in ["v688_extended", "v697_upgraded", "v697_resaved"] {
        let calls = manager(fixture);
        let recorded = expected[fixture]["executable_calls"].as_array().unwrap();
        assert_eq!(calls.len(), recorded.len(), "{fixture}");
        for (call, r) in calls.iter().zip(recorded) {
            assert_eq!(call.name, r["name"].as_str().unwrap(), "{fixture}");
            assert_eq!(call.key_hex(), r["key"].as_str().unwrap(), "{fixture}");
            let pipeline = match call.pipeline {
                Pipeline::File => 1,
                Pipeline::Url => 2,
            };
            assert_eq!(pipeline, r["pipeline_type"], "{fixture} {}", call.name);
            assert_eq!(call.call.description(), r_description(r), "{fixture}");
            let ActualCall::Process(process) = &call.call else {
                assert_ne!(r["call_type"], 157, "{fixture} {}", call.name);
                continue;
            };
            assert_eq!(r["call_type"], 157);
            assert_eq!(process.executable, r["executable_path"].as_str().unwrap());
            assert_eq!(json!(process.arguments), r["parameter_templates"]);
            assert_eq!(process.timeout_seconds, r["timeout"].as_u64().unwrap());
            assert_eq!(process.long_lived, r["long_lived"]);
            let rules = r["rules"].as_array().unwrap();
            assert_eq!(process.rules.len(), rules.len());
            for (rule, recorded) in process.rules.iter().zip(rules) {
                assert_eq!(rule.parameter.code(), recorded[0].as_i64().unwrap());
                assert_eq!(rule.token, recorded[1].as_str().unwrap());
                let processor = SerialisableObject::from_tuple_str(&recorded[2].to_string())
                    .and_then(|object| domain::string_processor(&object))
                    .unwrap();
                assert_eq!(rule.processor, processor, "{fixture} {}", call.name);
            }
            // (v688 behaviour has no responses to parse or import)
            assert_eq!(r["parsable_response_source_type"], 0);
            assert_eq!(r["importable_response_source_type"], 0);
        }
    }
}

/// What the list's command column shows, from v697's own description.
fn r_description(recorded: &Value) -> String {
    match recorded["call_type"].as_i64().unwrap() {
        160 => "-hardcoded- Call OS default file launcher".into(),
        161 => "-hardcoded- Call OS default URL launcher".into(),
        _ => recorded["command_description"].as_str().unwrap().to_owned(),
    }
}

#[test]
fn the_flags_v697_dropped_keep_what_was_stored_or_take_v688s_defaults() {
    let viewer = |fixture: &str| {
        let calls = manager(fixture);
        let call = calls
            .into_iter()
            .find(|c| c.name == "fixture viewer")
            .unwrap();
        let ActualCall::Process(process) = call.call else {
            panic!("a process call")
        };
        process
    };
    // stored by v688 with both flags off; v697's update keeps the version 1
    // call as it is
    for fixture in ["v688_extended", "v697_upgraded"] {
        let process = viewer(fixture);
        assert!(!process.hide_terminal && !process.text, "{fixture}");
    }
    // saved again by v697 at version 3, which has neither flag
    let process = viewer("v697_resaved");
    assert!(process.hide_terminal && process.text);
    assert_eq!(
        process
            .rules
            .iter()
            .map(|r| r.parameter)
            .collect::<Vec<_>>(),
        [Parameter::Hash, Parameter::Path]
    );
}

#[test]
fn v697s_upgrades_of_older_calls_read_the_same_as_its_results() {
    let expected = hydrus_testkit::fixture_json("legacy_db/v697.expected.json");
    let mut seen = 0;
    for vector in expected["upgrade_vectors"].as_array().unwrap() {
        let decode = |object: &Value| {
            let socket = if object[0] == 156 {
                object.clone()
            } else {
                json!([156, "a call", 1, ["ab".repeat(32), 1, object]])
            };
            let mut calls =
                exchange::decode_manager(&json!([155, 1, [26, 3, [[2, socket]]]]).to_string())
                    .unwrap()
                    .calls;
            let mut call = calls.remove(0);
            // (the flags v697 dropped are compared above)
            if let ActualCall::Process(process) = &mut call.call {
                process.hide_terminal = true;
                process.text = true;
            }
            call
        };
        match vector["stored"][0].as_i64().unwrap() {
            156 | 157 => {}
            _ => continue,
        }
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
fn packages_stay_v688s_version_1() {
    let expected = hydrus_testkit::fixture_json("legacy_db/v697.expected.json");
    let socket = expected["upgrade_vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "callable socket v1")
        .unwrap();
    assert!(exchange::decode_text(&socket["stored"].to_string()).is_ok());
    assert!(exchange::decode_text(&socket["upgraded"].to_string()).is_err());
}
