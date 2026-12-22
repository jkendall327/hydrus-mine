//! Only publish hydrus.db after its storage locations have been redirected.
//! A partially imported database still points at the original media.
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use hydrus_core::{Mime, Sha256};
use hydrus_legacy::{LegacyDb, OpenMode, OpenOptions, db::DATABASE_FILES};
use hydrus_store::store::DB_FILE_NAME;
use hydrus_store::transfer::{TransferMode, transfer_media};

// SQLite can leave an empty rollback journal (TRUNCATE) or invalidate
// the 28-byte header (PERSIST) when closing a healthy database.
fn inactive_journal(path: &Path) -> std::io::Result<bool> {
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(e),
    };
    let size = file.metadata()?.len();
    if size < 28 {
        return Ok(size == 0);
    }
    let mut header = [0; 28];
    file.read_exact(&mut header)?;
    Ok(header == [0; 28])
}

/// Accept either the installation or a custom database directory.
pub(super) fn database(folder: &Path) -> Result<PathBuf> {
    let dir = if folder.join("client.db").is_file() {
        folder.to_owned()
    } else if folder.join("db/client.db").is_file() {
        folder.join("db")
    } else {
        bail!("No client.db found. Choose a Hydrus v688 installation or its database folder.");
    };
    let dir = dir.canonicalize()?;
    for (_, name) in DATABASE_FILES {
        ensure!(
            dir.join(name).is_file(),
            "Missing {name}. Choose a complete Hydrus database."
        );
        ensure!(
            !dir.join(format!("{name}-wal")).try_exists()?
                && inactive_journal(&dir.join(format!("{name}-journal")))?,
            "Close Hydrus cleanly before migrating. If it crashed, reopen and close it first."
        );
    }
    ensure!(
        !dir.join("client_running").try_exists()?,
        "Close Hydrus before migrating."
    );
    Ok(dir)
}

/// Suggest a new sibling without ever reusing an existing library.
pub(super) fn destination(parent: &Path, source: &Path) -> Result<PathBuf> {
    let parent = parent.canonicalize()?;
    ensure!(
        !parent.starts_with(source),
        "Choose a location outside the old database."
    );
    for n in 1..=1000 {
        let dir = parent.join(if n == 1 {
            "hydrus-rs".into()
        } else {
            format!("hydrus-rs-{n}")
        });
        if !dir.try_exists()? {
            return Ok(dir);
        }
    }
    bail!("Choose a different location for the new library.")
}

fn check_storage(source: &Path, dest: &Path) -> Result<()> {
    let db = LegacyDb::open_with(
        source,
        OpenOptions {
            mode: OpenMode::Immutable,
            ..OpenOptions::default()
        },
    )?;
    let storage = db.file_storage()?;
    for (id, path) in &storage.locations {
        if storage.subfolders.iter().any(|(_, key)| key == id) {
            let root = source.join(path);
            ensure!(
                root.is_dir(),
                "Connect the drive containing {} and try again.",
                root.display()
            );
            ensure!(
                !dest.starts_with(root.canonicalize()?),
                "Choose a location outside Hydrus media storage."
            );
        }
    }
    Ok(())
}

pub(super) fn migrate(source: &Path, dest: &Path, progress: impl Fn(&str)) -> Result<String> {
    progress("Checking the database and media drives…");
    ensure!(
        database(source)? == source,
        "The selected database has changed."
    );
    let parent = dest
        .parent()
        .context("Choose a new library location.")?
        .canonicalize()?;
    ensure!(
        dest.parent() == Some(&parent) && !dest.starts_with(source) && dest.to_str().is_some(),
        "Choose a location outside the old database."
    );
    check_storage(source, dest)?;
    // Exclusive creation also protects against a second launcher winning the race.
    fs::create_dir(dest)
        .with_context(|| format!("Cannot create {}. Choose another location", dest.display()))?;
    let result = build(source, dest, progress);
    if result.is_err() {
        // This directory was created exclusively by this run.
        fs::remove_dir_all(dest).with_context(|| {
            format!(
                "Could not clean up incomplete migration at {}",
                dest.display()
            )
        })?;
    }
    result
}

fn build(source: &Path, dest: &Path, progress: impl Fn(&str)) -> Result<String> {
    progress("Importing the database and rebuilding search indexes…");
    let staging = dest.join("migration.db");
    let report = hydrus_store::import::import_legacy(source, &staging)?;
    let assets = source.join("static");
    if assets.is_dir() {
        hydrus_store::transfer::copy_assets(&assets, &dest.join("static"))
            .context("Copying custom assets")?;
    }
    let mut details = String::new();
    if !report.warnings.is_empty() {
        fs::write(
            dest.join("migration-warnings.txt"),
            report.warnings.join("\n"),
        )?;
        details = format!(
            " {} warnings saved in migration-warnings.txt.",
            report.warnings.len()
        );
    }
    progress("Creating hardlinks for media and thumbnails…");
    let media = transfer_media(&staging, &dest.join("client_files"), TransferMode::Hardlink)
        .context("Linking media. Check that each drive supports hardlinks and has free space")?;
    progress("Checking the linked originals…");
    let publish = verify_originals(&staging).and_then(|()| {
        fs::rename(staging, dest.join(DB_FILE_NAME)).context("Publishing the library")
    });
    if let Err(error) = publish {
        // Only directories newly created by this transfer. The caller cleans
        // up the library itself, but other drives have sibling directories.
        for path in &media.destinations {
            if !path.starts_with(dest) {
                fs::remove_dir_all(path)
                    .with_context(|| format!("Cleaning up {}", path.display()))?;
            }
        }
        return Err(error);
    }
    Ok(format!(
        "Linked {} files across {} storage locations.{}",
        media.files,
        media.destinations.len(),
        details
    ))
}

// An unmounted drive may leave an empty directory behind. Counting links
// alone would also count thumbnails, hiding missing originals.
fn verify_originals(staging: &Path) -> Result<()> {
    let conn =
        rusqlite::Connection::open_with_flags(staging, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let storage = hydrus_store::storage::FileStorage::load(&conn)?;
    let services = hydrus_store::services::ServiceRegistry::load(&conn)?;
    let local = hydrus_store::content::DomainRoles::new(&services)?.local_file_storage;
    let mut stmt = conn.prepare(
        "SELECT h.sha256, f.mime FROM file_domain_current d JOIN hashes h USING (hash_id)
         LEFT JOIN files f USING (hash_id) WHERE d.service_id = ?1",
    )?;
    let mut rows = stmt.query([local])?;
    while let Some(row) = rows.next()? {
        let hash = Sha256::from_slice(row.get_ref(0)?.as_blob()?)?;
        let mime = Mime::from_code(row.get(1)?).context("Unknown media type")?;
        ensure!(
            storage
                .expected_file_path(&hash, mime)
                .is_some_and(|p| p.is_file()),
            "Missing original {hash}. Check that all media drives are connected and the file exists in Hydrus, then try again."
        );
    }
    Ok(())
}
