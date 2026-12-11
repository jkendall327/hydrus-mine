//! Network sessions (`ClientNetworkingSessions.NetworkSessionManagerSessionContainer`,
//! type 96): the cookies the client holds for a network context.
//!
//! Versions 1 and 2 (v688) store a session's cookies as a pickled
//! `requests` cookie jar (version 1 pickled the whole `requests.Session`),
//! read here with [`crate::pickle`]. v697's database update rewrote every
//! container as version 3, the cookies a list of `( name, value, domain,
//! path, expires )` tuples, then re-saved them as version 4, which adds the
//! time the session was last touched. A tuple keeps nothing else, so v697
//! makes every such cookie as `CreateCookie` does: not secure, no other
//! attributes. The last-touched time is v697's alone (it clears session
//! cookies once a session goes unused for a while); v688 behaviour has no
//! use for it, so it is not read.

use super::util::{DecodeResult, int, malformed, opt_string, tuple};
use crate::pickle::{self, Pickled};
use crate::pyjson::PyJson;
use crate::serialisable::{SerialisableError, SerialisableObject, SerialisableType};

const KIND: SerialisableType = SerialisableType(96);
const NETWORK_CONTEXT: SerialisableType = SerialisableType(47);

/// A stored cookie (the fields of Python's `http.cookiejar.Cookie` that
/// matter for sending it back).
#[derive(Debug, Clone, PartialEq)]
pub struct StoredCookie {
    pub name: String,
    /// `None` for a cookie set without a value.
    pub value: Option<String>,
    pub domain: String,
    pub path: String,
    /// Seconds since the epoch; `None` for a session cookie.
    pub expires: Option<i64>,
    pub secure: bool,
    /// Other attributes (`HttpOnly`, `SameSite`, ...), with their values.
    pub rest: Vec<(String, Option<String>)>,
}

/// A network session: its context and cookies.
#[derive(Debug, Clone, PartialEq)]
pub struct NetworkSession {
    /// `CC.NETWORK_CONTEXT_*`: 0 global, 2 domain, ...
    pub context_type: i64,
    pub context_data: Option<String>,
    /// In the jar's order: domains, then paths within them, then names, each
    /// in the order they were first added.
    pub cookies: Vec<StoredCookie>,
}

fn bad(detail: impl Into<String>) -> SerialisableError {
    malformed(KIND, detail)
}

impl NetworkSession {
    pub fn from_object(object: &SerialisableObject) -> DecodeResult<Self> {
        object.expect_kind(KIND)?;
        object.check_not_future()?;
        if !matches!(object.version, 1..=4) {
            return Err(SerialisableError::UnsupportedVersion {
                kind: KIND,
                version: object.version,
                detail: "session containers are versions 1 to 4",
            });
        }
        let info = object.info();
        let (context, cookies) = match (object.version, info.as_list()) {
            (1..=3, Some([context, cookies])) => (context, cookies),
            (4, Some([context, cookies, _last_touched])) => (context, cookies),
            _ => return Err(bad("a session container has the wrong number of fields")),
        };
        let context = SerialisableObject::from_tuple(context)
            .map_err(|e| bad(format!("network context: {e}")))?;
        context.expect_kind(NETWORK_CONTEXT)?;
        let context_info = context.info();
        let [context_type, context_data] = tuple::<2>(NETWORK_CONTEXT, &context_info, "context")?;
        let cookies = if object.version >= 3 {
            tuple_cookies(cookies)?
        } else {
            pickled_cookies(object.version, cookies)?
        };
        Ok(NetworkSession {
            context_type: int(NETWORK_CONTEXT, context_type, "context type")?,
            context_data: opt_string(NETWORK_CONTEXT, context_data, "context data")?,
            cookies,
        })
    }
}

/// A version 1 or 2 container's pickled cookies.
fn pickled_cookies(version: u32, pickled: &PyJson) -> DecodeResult<Vec<StoredCookie>> {
    let hex_text = pickled
        .as_str()
        .ok_or_else(|| bad("pickled cookies are not a string"))?;
    let bytes = hex::decode(hex_text).map_err(|_| bad("pickled cookies are not hex"))?;
    let value = pickle::read(&bytes).map_err(|e| bad(e.to_string()))?;
    // version 1 pickled the whole session; its jar is its `cookies`
    let jar = if version == 1 {
        value
            .state()
            .and_then(|s| s.get("cookies"))
            .cloned()
            .ok_or_else(|| bad("a pickled session without cookies"))?
    } else {
        value
    };
    jar_cookies(&jar)
}

/// A version 3 or 4 container's cookie tuples, in stored order (the order
/// v697's jar iterates them, as v688's pickled jar is read).
fn tuple_cookies(cookies: &PyJson) -> DecodeResult<Vec<StoredCookie>> {
    let cookies = cookies
        .as_list()
        .ok_or_else(|| bad("the cookie tuples are not a list"))?;
    cookies
        .iter()
        .map(|cookie| {
            let Some([name, value, domain, path, expires]) = cookie.as_list() else {
                return Err(bad("a cookie tuple does not have five fields"));
            };
            let text = |value: &PyJson, what: &str| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| bad(format!("a cookie's {what} is not a string")))
            };
            Ok(StoredCookie {
                name: text(name, "name")?,
                value: if value.is_null() {
                    None
                } else {
                    Some(text(value, "value")?)
                },
                domain: text(domain, "domain")?,
                path: text(path, "path")?,
                expires: if expires.is_null() {
                    None
                } else if let Some(seconds) = expires.as_i64() {
                    Some(seconds)
                } else {
                    let seconds = expires
                        .as_f64()
                        .ok_or_else(|| bad("a cookie's expiry is not a number"))?;
                    Some(seconds as i64)
                },
                // (v697's `CreateCookie`)
                secure: false,
                rest: Vec::new(),
            })
        })
        .collect()
}

/// The cookies of a pickled cookie jar, in the order Python iterates them.
pub fn jar_cookies(jar: &Pickled) -> DecodeResult<Vec<StoredCookie>> {
    let state = jar
        .state()
        .ok_or_else(|| bad("a cookie jar has no state"))?;
    let Some(Pickled::Dict(domains)) = state.get("_cookies") else {
        return Err(bad("a cookie jar has no cookies dict"));
    };
    let mut out = Vec::new();
    for paths in values(domains)? {
        let Pickled::Dict(paths) = paths else {
            return Err(bad("a domain's cookies are not a dict"));
        };
        for names in values(paths)? {
            let Pickled::Dict(names) = names else {
                return Err(bad("a path's cookies are not a dict"));
            };
            for cookie in values(names)? {
                out.push(cookie_of(cookie)?);
            }
        }
    }
    Ok(out)
}

/// A dict's values, in order (Python dicts keep insertion order, and the
/// cookie jar iterates them so).
fn values(pairs: &[(Pickled, Pickled)]) -> DecodeResult<Vec<&Pickled>> {
    pairs
        .iter()
        .map(|(k, v)| {
            k.as_str()
                .map(|_| v)
                .ok_or_else(|| bad("a cookie jar key is not a string"))
        })
        .collect()
}

fn cookie_of(cookie: &Pickled) -> DecodeResult<StoredCookie> {
    let state = cookie.state().ok_or_else(|| bad("a cookie has no state"))?;
    let text = |key: &str| -> DecodeResult<String> {
        state
            .get(key)
            .and_then(Pickled::as_str)
            .map(str::to_owned)
            .ok_or_else(|| bad(format!("a cookie's {key} is not a string")))
    };
    let value = match state.get("value") {
        None | Some(Pickled::None) => None,
        Some(Pickled::Str(s)) => Some(s.clone()),
        Some(_) => return Err(bad("a cookie's value is not a string")),
    };
    let expires = match state.get("expires") {
        None | Some(Pickled::None) => None,
        Some(Pickled::Int(i)) => Some(*i),
        Some(Pickled::Float(f)) => Some(*f as i64),
        Some(_) => return Err(bad("a cookie's expiry is not a number")),
    };
    let rest = match state.get("_rest") {
        None | Some(Pickled::None) => Vec::new(),
        Some(Pickled::Dict(pairs)) => pairs
            .iter()
            .map(|(k, v)| {
                let key = k
                    .as_str()
                    .ok_or_else(|| bad("a cookie attribute is not a string"))?;
                let value = match v {
                    Pickled::None => None,
                    Pickled::Str(s) => Some(s.clone()),
                    Pickled::Int(i) => Some(i.to_string()),
                    Pickled::Bool(b) => Some(b.to_string()),
                    _ => return Err(bad("a cookie attribute's value is not simple")),
                };
                Ok((key.to_owned(), value))
            })
            .collect::<DecodeResult<_>>()?,
        Some(_) => return Err(bad("a cookie's attributes are not a dict")),
    };
    Ok(StoredCookie {
        name: text("name")?,
        value,
        domain: text("domain")?,
        path: text("path")?,
        expires,
        secure: state
            .get("secure")
            .and_then(Pickled::as_bool)
            .unwrap_or(false),
        rest,
    })
}
