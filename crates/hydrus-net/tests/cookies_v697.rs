//! Cookies imported from databases the v697 reference updated or wrote
//! (`oracle/make_v697_fixtures.py`) are sent as v697 sends them: the
//! `Cookie` header `requests` builds from v697's own reading of each stored
//! session (`v697.expected.json`), against the header the engine builds from
//! the imported session.

use hydrus_net::cookies::{CookieUrl, cookie_header};
use std::sync::Arc;

use hydrus_store::Store;
use hydrus_store::network::{self, NetworkContext};

fn imported(fixture: &str) -> (tempfile::TempDir, Arc<Store>) {
    let source = hydrus_testkit::legacy_fixture(fixture);
    let dest = tempfile::tempdir().unwrap();
    let path = dest.path().join(hydrus_store::store::DB_FILE_NAME);
    let report = hydrus_store::import::import_legacy(source.path(), &path).unwrap();
    assert!(
        !report.warnings.iter().any(|w| w.contains("cookie")),
        "{:?}",
        report.warnings
    );
    let store = Store::open(dest.path()).unwrap();
    (dest, store)
}

fn header(store: &Store, url: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url).unwrap();
    let host = parsed.host_str().unwrap().to_owned();
    // (the engine's session for a request: its domain's)
    let cookies = store
        .read(|conn| {
            let session = network::session_for(conn, &NetworkContext::domain(&host))?;
            network::cookies(conn, &session)
        })
        .unwrap();
    let now = 1_800_000_000;
    cookie_header(
        &cookies,
        &CookieUrl::new(parsed.scheme(), &host, parsed.path(), ""),
        now,
    )
}

#[test]
fn imported_v697_cookies_are_sent_as_v697_sends_them() {
    let expected = hydrus_testkit::fixture_json("legacy_db/v697.expected.json");
    for fixture in ["v697_upgraded", "v697_resaved"] {
        let (_dir, store) = imported(fixture);
        let mut checked = 0;
        for session in expected[fixture]["sessions"].as_array().unwrap() {
            let domain = session["context_data"].as_str().unwrap();
            for (url, sent) in session["cookie_headers"].as_object().unwrap() {
                // (each session's own domain's requests)
                let host = reqwest::Url::parse(url)
                    .unwrap()
                    .host_str()
                    .unwrap()
                    .to_owned();
                if !host.ends_with(domain) {
                    continue;
                }
                assert_eq!(
                    header(&store, url).as_deref(),
                    sent.as_str(),
                    "{fixture} {url}"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 4, "{fixture}");
    }
}

/// The v688 database they came from keeps the secure flag that v697's
/// cookie tuples drop, so its secure cookie is not sent over plain http.
#[test]
fn the_v688_source_still_keeps_its_secure_cookie_to_https() {
    let (_dir, store) = imported("v688_extended");
    assert_eq!(
        header(&store, "https://example.com/gallery/1").as_deref(),
        Some("pref=dark mode; sid=abc123; flag")
    );
    assert_eq!(
        header(&store, "http://example.com/gallery/1").as_deref(),
        Some("sid=abc123; flag")
    );
    let (_dir, store) = imported("v697_upgraded");
    assert_eq!(
        header(&store, "http://example.com/gallery/1").as_deref(),
        Some("pref=dark mode; sid=abc123; flag")
    );
}
