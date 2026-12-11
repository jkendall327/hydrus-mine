//! Typed decoders for the serialised objects the importer and the Client
//! API need.
//!
//! Each decoder accepts every version of its object that can occur in a
//! v688 database and normalises it to v688's meaning, applying the
//! reference's `_UpdateSerialisableInfo` upgrades where an object might not
//! have been re-saved since an older version (these are all small field
//! additions with defaults). Objects newer than v688 are rejected, but for
//! the four types v697 changed (sessions, URL class parameters, callable
//! sockets and local process calls), accepted up to v697's versions.
//!
//! | object | type | versions accepted |
//! |---|---|---|
//! | [`ServiceConfig`] (service dictionaries) | 21 | 1, 2 |
//! | [`ClientApiManager`] / [`ApiPermissions`] | 75 / 76 | 1 / 1, 2 |
//! | [`TagFilter`] | 44 | 1 |
//! | [`TagDisplayManager`] / [`TagAutocompleteOptions`] | 79 / 85 | 1-4 / 1-5 |
//! | [`FavouriteSearchManager`] / [`FileSearchContext`] | 81 / 15 | 1 / 1-5 |
//! | [`MediaSort`], [`MediaCollect`], [`TagSort`] | 49, 78, 101 | 1-3, 1-2, 1 |
//! | [`LocationContext`], [`TagContext`] | 103, 80 | 1, 1-2 |
//! | [`ClientOptions`] | 22 | 8 (every v688 database; see its docs) |
//! | [`DuplicateMergeOptions`] / [`NoteImportOptions`] (in the client options) | 43 / 153 | 8 / 1 |
//! | [`domain::url_class_settings`] (domain manager: URL classes, parser links) | 53 | 7 (URL classes 15, parameters 1-2, or 3 from v697; see its docs) |
//! | [`NetworkSession`] (cookies; a pickled jar, see [`crate::pickle`], or v697's tuples) | 96 | 1, 2 (v688), 3, 4 (v697) |
//! | [`domain::custom_headers`] (domain manager: custom HTTP headers) | 53 | 7 |
//! | [`parsers::downloaders`] (domain manager: GUGs 69/70, page parsers 58 with content parsers 30, subsidiary parsers 135 and formulas) | 53 | 7 (GUGs 1, page parsers 3, content parsers 7; see [`parsers`]) |
//! | [`import_options::manager`] (import option defaults; see [`import_options`]) | 144 | 1 |
//! | [`subscriptions::subscription`] / [`subscriptions::query_header`] | 88 / 87 | 1-4 (old-style import options: see [`legacy_import_options`]) / 1-3 |
//! | [`subscriptions::query_log`] (a query's history: gallery log 67 of gallery seeds 66, file seed cache 8 of file seeds 57) | 86 | 1 (gallery seeds 1-4, file seed cache 8, file seeds 1-8) |
//! | [`LegacyOptions`] (the YAML `options` table) | — | — |

pub mod auto_resolution;
pub mod bandwidth;
mod client_api;
mod client_options;
pub mod domain;
mod duplicates;
pub mod export_folders;
mod favourites;
pub mod gui_sessions;
pub mod import_folders;
pub mod import_options;
pub mod legacy_import_options;
mod legacy_options;
mod location;
pub mod logins;
pub mod parsers;
pub mod predicate_encode;
pub mod predicates;
mod services;
mod sessions;
pub mod sidecars;
mod sort;
pub mod subscriptions;
mod tag_display;
mod tag_filter;
pub mod tag_summary;
pub(crate) mod util;

pub use client_api::{ApiPermission, ApiPermissions, ClientApiManager};
pub use client_options::{ClientOptions, recent_predicates};
pub use duplicates::{ArchiveSync, DuplicateMergeOptions, MergeAction, NoteImportOptions};
pub use favourites::{FavouriteSearch, FavouriteSearchManager, FileSearchContext, SearchType};
pub use legacy_options::{LegacyOptions, YamlValue};
pub use location::{LocationContext, TagContext};
pub use services::{
    ClientApiServiceConfig, Credentials, FractionPosition, IpfsConfig, LikeRatingConfig,
    NumericalRatingConfig, RatingColours, RatingDisplay, RatingState, RemoteConfig,
    RepositoryConfig, RepositoryMetadata, RepositoryUpdatePeriod, RestrictedConfig, Rgb,
    ServiceConfig, StarAppearance, StarShape, repository_metadata,
};
pub use sessions::{NetworkSession, StoredCookie, jar_cookies};
pub use sort::{MediaCollect, MediaSort, MediaSortType, SortOrder, TagSort};
pub use tag_display::{TagAutocompleteOptions, TagDisplayManager};
pub use tag_filter::{CompiledTagFilter, TagFilter, TagRule};
