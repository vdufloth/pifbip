//! Live SSH tests. Skipped unless `PIFBIP_SSH_TEST_HOST` names a host reachable
//! with key/agent auth whose filesystem is this machine's (e.g. `localhost`),
//! so results can be checked through local paths.
//!
//! ```sh
//! PIFBIP_SSH_TEST_HOST=localhost \
//! PIFBIP_SSH_TEST_ARGS="-o UserKnownHostsFile=/tmp/kh -o StrictHostKeyChecking=accept-new" \
//!   cargo test -p pifbip-core --test ssh_store -- --test-threads=1
//! ```

use std::fs;
use std::sync::Arc;

use pifbip_core::location::{Location, LocationSpec, SshOptions, SshStore};
use pifbip_core::{Outcome, SortSession};
use tempfile::tempdir;

fn test_host() -> Option<(String, SshOptions)> {
    let host = std::env::var("PIFBIP_SSH_TEST_HOST").ok()?;
    let extra_args = std::env::var("PIFBIP_SSH_TEST_ARGS")
        .unwrap_or_default()
        .split_whitespace()
        .map(String::from)
        .collect();
    let options = SshOptions {
        extra_args,
        ..SshOptions::default()
    };
    Some((host, options))
}

#[test]
fn remote_origin_to_local_destination_and_back() {
    let Some((host, options)) = test_host() else {
        eprintln!("skipped: PIFBIP_SSH_TEST_HOST not set");
        return;
    };
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    fs::write(src.path().join("it's a pic.jpg"), b"jpegbytes").unwrap();
    fs::write(src.path().join(".hidden"), b"no").unwrap();
    fs::create_dir(dst.path().join("existing")).unwrap();

    let spec = LocationSpec::parse_ssh(&format!("{host}:{}", src.path().display())).unwrap();
    let origin = Location::open(&spec, &options).unwrap();
    let destination = Location::local(dst.path().into());
    let mut session = SortSession::open(origin, destination, 0).unwrap();

    assert_eq!(session.file_names()[..], ["it's a pic.jpg"]);
    let (store, path) = session.current_source().unwrap();
    assert_eq!(
        fs::read(store.fetch_local(&path).unwrap()).unwrap(),
        b"jpegbytes"
    );

    assert!(matches!(session.move_to("pics"), Outcome::Moved { .. }));
    assert_eq!(
        fs::read(dst.path().join("pics/it's a pic.jpg")).unwrap(),
        b"jpegbytes"
    );
    assert!(!src.path().join("it's a pic.jpg").exists());

    assert_eq!(session.go_back(), Outcome::Undone);
    assert!(src.path().join("it's a pic.jpg").exists());
}

#[test]
fn local_origin_to_remote_destination_lists_subdirs_and_resolves_collisions() {
    let Some((host, options)) = test_host() else {
        eprintln!("skipped: PIFBIP_SSH_TEST_HOST not set");
        return;
    };
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    fs::write(src.path().join("a.txt"), b"new").unwrap();
    fs::create_dir(dst.path().join("docs")).unwrap();
    fs::write(dst.path().join("docs/a.txt"), b"old").unwrap();

    let destination = Location {
        store: Arc::new(SshStore::connect(&host, options).unwrap()),
        root: dst.path().into(),
    };
    let mut session =
        SortSession::open(Location::local(src.path().into()), destination, 0).unwrap();

    assert_eq!(session.subdir_listing(), ["docs"]);
    match session.move_to("docs") {
        Outcome::Moved { dest_name, .. } => assert_eq!(dest_name, "a_1.txt"),
        other => panic!("expected move, got {other:?}"),
    }
    assert_eq!(fs::read(dst.path().join("docs/a_1.txt")).unwrap(), b"new");
    assert_eq!(fs::read(dst.path().join("docs/a.txt")).unwrap(), b"old");
}

#[test]
fn bad_host_reports_ssh_error() {
    let Some((_, options)) = test_host() else {
        eprintln!("skipped: PIFBIP_SSH_TEST_HOST not set");
        return;
    };
    let err = SshStore::connect("pifbip-no-such-host.invalid", options)
        .err()
        .expect("connecting to an invalid host must fail");
    assert!(err.to_string().contains("cannot connect"), "{err}");
}

/// Regression: undoing reads the remote file through the download cache. A
/// second, different file later moved to the same remote path must not be
/// served from the first file's stale cached copy.
#[test]
fn undo_never_restores_stale_cached_bytes() {
    let Some((host, options)) = test_host() else {
        eprintln!("skipped: PIFBIP_SSH_TEST_HOST not set");
        return;
    };
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    for (dir, bytes) in [("one", b"first"), ("two", b"other")] {
        fs::create_dir(src.path().join(dir)).unwrap();
        fs::write(src.path().join(dir).join("a.jpg"), bytes).unwrap();
    }
    let destination = Location {
        store: Arc::new(SshStore::connect(&host, options).unwrap()),
        root: dst.path().into(),
    };
    let mut session =
        SortSession::open(Location::local(src.path().into()), destination, 1).unwrap();

    assert!(matches!(session.move_to("x"), Outcome::Moved { .. }));
    assert_eq!(session.go_back(), Outcome::Undone); // caches x/a.jpg = "first"
    assert!(matches!(session.skip(), Outcome::Skipped));
    assert!(matches!(session.move_to("x"), Outcome::Moved { .. })); // x/a.jpg = "other"
    assert_eq!(session.go_back(), Outcome::Undone);

    assert_eq!(fs::read(src.path().join("two/a.jpg")).unwrap(), b"other");
    assert_eq!(fs::read(src.path().join("one/a.jpg")).unwrap(), b"first");
}

/// Both sides on one host share a single connection, so moves are remote renames.
#[test]
fn same_host_pair_shares_one_connection() {
    let Some((host, options)) = test_host() else {
        eprintln!("skipped: PIFBIP_SSH_TEST_HOST not set");
        return;
    };
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    fs::write(src.path().join("a.txt"), b"x").unwrap();
    let spec = |dir: &std::path::Path| {
        LocationSpec::parse_ssh(&format!("{host}:{}", dir.display())).unwrap()
    };

    let (origin, destination) =
        Location::open_pair(&spec(src.path()), &spec(dst.path()), &options).unwrap();
    assert!(Arc::ptr_eq(&origin.store, &destination.store));

    let mut session = SortSession::open(origin, destination, 0).unwrap();
    assert!(matches!(session.move_to("docs"), Outcome::Moved { .. }));
    assert!(dst.path().join("docs/a.txt").exists());
}
