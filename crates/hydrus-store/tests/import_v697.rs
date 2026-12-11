//! Importing databases the v697 reference updated or wrote
//! (`oracle/make_v697_fixtures.py`) gives the native store importing their
//! v688 source gives, but for what v697 itself changed in them.

use std::collections::BTreeMap;
use std::path::Path;

use hydrus_store::import::{ImportReport, import_legacy};
use rusqlite::Connection;
use rusqlite::types::ValueRef;

struct Imported {
    _dir: tempfile::TempDir,
    report: ImportReport,
    tables: BTreeMap<String, Vec<String>>,
}

fn import(fixture: &str) -> Imported {
    let source = hydrus_testkit::legacy_fixture(fixture);
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("hydrus.db");
    let report =
        import_legacy(source.path(), &dest).unwrap_or_else(|e| panic!("{fixture} imports: {e}"));
    let tables = contents(&dest);
    Imported {
        _dir: dir,
        report,
        tables,
    }
}

/// Every table's rows, each as text, sorted.
fn contents(path: &Path) -> BTreeMap<String, Vec<String>> {
    let conn = Connection::open(path).unwrap();
    let names: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    names
        .into_iter()
        .map(|name| {
            let mut statement = conn.prepare(&format!("SELECT * FROM \"{name}\"")).unwrap();
            let columns = statement.column_count();
            let mut rows: Vec<String> = statement
                .query_map([], |row| {
                    Ok((0..columns)
                        .map(|i| match row.get_ref(i).unwrap() {
                            ValueRef::Null => "NULL".to_owned(),
                            ValueRef::Integer(n) => n.to_string(),
                            ValueRef::Real(f) => f.to_string(),
                            ValueRef::Text(t) => format!("{:?}", String::from_utf8_lossy(t)),
                            ValueRef::Blob(b) => format!("x'{}'", hex::encode(b)),
                        })
                        .collect::<Vec<_>>()
                        .join(" | "))
                })
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            rows.sort();
            (name, rows)
        })
        .collect()
}

/// Columns of a dumped row.
fn columns(row: &str) -> Vec<&str> {
    row.split(" | ").collect()
}

/// A GUI session's page keys are made afresh each time a client loads it,
/// and its hash covers them; its time is when the import ran.
fn without_page_keys(row: &str) -> String {
    let mut columns = columns(row);
    columns.truncate(3);
    let mut out = String::new();
    let mut rest = columns[2];
    while let Some(at) = rest.find(r#"\"key\":\""#) {
        let start = at + r#"\"key\":\""#.len();
        out.push_str(&rest[..start]);
        rest = &rest[start + 64..];
    }
    out.push_str(rest);
    format!("{} | {out}", columns[0])
}

#[test]
fn v697_databases_import_as_their_v688_source_does() {
    let source = import("v688_extended");
    for fixture in ["v697_upgraded", "v697_resaved"] {
        let imported = import(fixture);
        assert_eq!(
            imported.tables.keys().collect::<Vec<_>>(),
            source.tables.keys().collect::<Vec<_>>()
        );
        assert_eq!(
            imported.report.warnings, source.report.warnings,
            "{fixture}"
        );
        assert_eq!(imported.report.services, source.report.services);

        let mut extra_exit_sessions = 0;
        for (table, expected) in &source.tables {
            let got = &imported.tables[table];
            match table.as_str() {
                // SQLite's statistics, and the import's own temporary folder.
                "sqlite_stat1" | "sqlite_stat4" | "storage_locations" => {
                    assert_eq!(got.len(), expected.len(), "{fixture} {table}");
                }
                // Verbatim copies of the reference's stored objects: v697 saved
                // its own options and GUI sessions over v688's, and one more
                // "exit session" each time it shut down.
                "legacy_objects" => {
                    let exit = r#""json_dumps_named" | 104 | "exit session""#;
                    let keys = |rows: &Vec<String>| {
                        let mut keys: Vec<String> = rows
                            .iter()
                            .map(|row| columns(row)[..3].join(" | "))
                            .filter(|key| key != exit)
                            .collect();
                        keys.sort();
                        keys
                    };
                    assert_eq!(keys(got), keys(expected), "{fixture}");
                    extra_exit_sessions = got.len() - expected.len();
                    assert!(extra_exit_sessions >= 1, "{fixture}");
                }
                // The same GUI sessions, saved again by v697 with new page keys.
                "sessions" => {
                    let strip = |rows: &Vec<String>| {
                        rows.iter()
                            .map(|r| without_page_keys(r))
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(strip(got), strip(expected), "{fixture}");
                }
                // v697 keeps neither a cookie's secure flag nor its other
                // attributes (its update to tuple cookies drops them).
                "network_cookies" => {
                    let pref = |rows: &Vec<String>| {
                        rows.iter()
                            .filter(|r| r.contains(r#""pref""#))
                            .cloned()
                            .collect::<Vec<_>>()
                    };
                    let rest = |rows: &Vec<String>| {
                        rows.iter()
                            .filter(|r| !r.contains(r#""pref""#))
                            .cloned()
                            .collect::<Vec<_>>()
                    };
                    assert_eq!(rest(got), rest(expected), "{fixture}");
                    assert_eq!(
                        pref(expected),
                        [
                            r#"2 | "example.com" | "example.com" | "/gallery" | "pref" | "dark mode" | 2000000000 | 1 | "[[\"HttpOnly\",null]]""#
                        ]
                    );
                    assert_eq!(
                        pref(got),
                        [
                            r#"2 | "example.com" | "example.com" | "/gallery" | "pref" | "dark mode" | 2000000000 | 0 | "[]""#
                        ],
                        "{fixture}"
                    );
                }
                _ => assert_eq!(got, expected, "{fixture} {table}"),
            }
        }

        let mut rows = source.report.rows.clone();
        *rows.get_mut("legacy_objects").unwrap() += extra_exit_sessions as u64;
        assert_eq!(imported.report.rows, rows, "{fixture}");
    }
}

#[test]
fn other_versions_are_refused_with_what_to_do() {
    for (version, says) in [
        (
            687,
            "update it first by running hydrus client v697 on it once",
        ),
        (
            689,
            "update it first by running hydrus client v697 on it once",
        ),
        (
            696,
            "update it first by running hydrus client v697 on it once",
        ),
        (698, "newer hydrus client than v697"),
    ] {
        let source = hydrus_testkit::legacy_fixture("v688_extended");
        Connection::open(source.path().join("client.db"))
            .unwrap()
            .execute("UPDATE version SET version = ?1", [version])
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("hydrus.db");
        let error = import_legacy(source.path(), &dest).unwrap_err().to_string();
        assert!(error.contains(&format!("version {version}")), "{error}");
        assert!(error.contains(says), "{version}: {error}");
        assert!(!dest.exists());
    }
}
