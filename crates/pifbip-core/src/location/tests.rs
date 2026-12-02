use std::fs;
use std::path::PathBuf;

use tempfile::tempdir;

use super::*;
use crate::test_support::FakeRemoteStore;

#[test]
fn transfer_within_one_store_renames() {
    let dir = tempdir().unwrap();
    let from = dir.path().join("a.txt");
    fs::write(&from, b"hello").unwrap();
    let to = dir.path().join("b.txt");

    transfer(&LocalStore, &from, &LocalStore, &to).unwrap();

    assert!(!from.exists());
    assert_eq!(fs::read(&to).unwrap(), b"hello");
}

#[test]
fn transfer_across_stores_copies_then_deletes() {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    let from = src.path().join("a.txt");
    fs::write(&from, b"payload").unwrap();
    let to = dst.path().join("a.txt");

    transfer(&LocalStore, &from, &FakeRemoteStore::healthy(), &to).unwrap();

    assert!(!from.exists());
    assert_eq!(fs::read(&to).unwrap(), b"payload");
}

#[test]
fn transfer_keeps_original_when_copy_is_short() {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    let from = src.path().join("a.txt");
    fs::write(&from, b"payload").unwrap();
    let broken = FakeRemoteStore {
        truncate_uploads_by: 2,
        fail_nested_mkdir: false,
    };

    let err = transfer(&LocalStore, &from, &broken, &dst.path().join("a.txt")).unwrap_err();

    assert!(err.to_string().contains("expected 7"), "{err}");
    assert!(from.exists(), "original must survive a failed copy");
}

#[test]
fn resolve_collision_appends_counter() {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), b"").unwrap();
    fs::write(dir.path().join("a_1.txt"), b"").unwrap();

    let free = resolve_collision(&LocalStore, &dir.path().join("a.txt")).unwrap();

    assert_eq!(free, dir.path().join("a_2.txt"));
}

#[test]
fn open_rejects_missing_local_folder() {
    let spec = LocationSpec::Local("/definitely/not/here".into());
    assert!(Location::open(&spec, &SshOptions::default()).is_err());
}

#[test]
fn local_display_abbreviates_home() {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    assert_eq!(LocalStore.display(&home.join("Downloads")), "~/Downloads");
}

#[test]
fn open_pair_opens_both_and_names_the_failing_side() {
    let src = tempfile::tempdir().unwrap();
    let origin = LocationSpec::Local(src.path().into());
    let missing = LocationSpec::Local(src.path().join("nope"));

    let (o, d) = Location::open_pair(&origin, &origin, &SshOptions::default()).unwrap();
    assert_eq!(o.root, d.root);

    let err = Location::open_pair(&origin, &missing, &SshOptions::default())
        .err()
        .expect("missing destination must fail");
    assert!(err.to_string().starts_with("destination: "), "{err}");
}
