use std::fs;
use std::sync::Arc;

use tempfile::{TempDir, tempdir};

use super::*;
use crate::test_support::FakeRemoteStore;

/// Create `names` as files in `dir`, returning their paths sorted.
fn make_files(dir: &Path, names: &[&str]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = names
        .iter()
        .map(|n| {
            let p = dir.join(n);
            fs::write(&p, b"x").unwrap();
            p
        })
        .collect();
    paths.sort();
    paths
}

/// Local→local session over two temp dirs; keeps the dirs alive.
fn local_session(names: &[&str]) -> (TempDir, TempDir, SortSession) {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    let files = make_files(src.path(), names);
    let session = SortSession::from_file_list(
        files,
        Location::local(src.path().to_path_buf()),
        Location::local(dst.path().to_path_buf()),
    )
    .unwrap();
    (src, dst, session)
}

#[test]
fn open_lists_origin_files() {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    make_files(src.path(), &["b.txt", "a.txt"]);
    let s = SortSession::open(
        Location::local(src.path().into()),
        Location::local(dst.path().into()),
        0,
    )
    .unwrap();
    assert_eq!(s.file_names()[..], ["a.txt", "b.txt"]);
}

#[test]
fn move_advances_and_counts() {
    let (src, dst, mut s) = local_session(&["a.txt", "b.txt"]);

    assert_eq!(s.total(), 2);
    assert!(matches!(s.move_to("photos"), Outcome::Moved { .. }));
    assert_eq!(s.progress().moved, 1);
    assert_eq!(s.progress().index, 1);
    assert!(dst.path().join("photos").join("a.txt").exists());
    assert!(!src.path().join("a.txt").exists());
    assert_eq!(s.file_statuses(), [FileStatus::Moved, FileStatus::Pending]);
}

#[test]
fn skip_then_back_restores_counts() {
    let (_src, _dst, mut s) = local_session(&["a.txt", "b.txt"]);

    s.skip();
    assert_eq!(s.progress().skipped, 1);
    assert_eq!(s.progress().index, 1);

    // Go back to file 0 — the skip is undone.
    assert_eq!(s.go_back(), Outcome::Undone);
    assert_eq!(s.progress().skipped, 0);
    assert_eq!(s.progress().index, 0);
}

#[test]
fn move_then_back_restores_file_to_origin() {
    let (src, dst, mut s) = local_session(&["a.txt"]);
    let orig = src.path().join("a.txt");

    s.move_to("docs");
    assert!(!orig.exists());
    assert!(s.is_done());

    // Back from the end re-enters file 0 and restores it.
    assert_eq!(s.go_back(), Outcome::Undone);
    assert_eq!(s.progress().moved, 0);
    assert!(orig.exists());
    assert!(!dst.path().join("docs").join("a.txt").exists());
}

#[test]
fn move_after_skip_swaps_counts() {
    let (_src, _dst, mut s) = local_session(&["a.txt"]);

    s.skip();
    assert_eq!(s.progress().skipped, 1);
    s.go_back();
    // Now re-decide: move it instead.
    s.move_to("keep");
    assert_eq!(s.progress().skipped, 0);
    assert_eq!(s.progress().moved, 1);
}

#[test]
fn collision_resolves_to_suffixed_name() {
    let (_src, dst, mut s) = local_session(&["a.txt"]);
    // Pre-create a colliding file in the target subfolder.
    let sub = dst.path().join("dup");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("a.txt"), b"existing").unwrap();

    match s.move_to("dup") {
        Outcome::Moved { dest_name, .. } => assert_eq!(dest_name, "a_1.txt"),
        other => panic!("expected move, got {other:?}"),
    }
}

#[test]
fn go_back_at_start_reports_at_start() {
    let (_src, _dst, mut s) = local_session(&["a.txt"]);
    assert_eq!(s.go_back(), Outcome::AtStart);
}

#[test]
fn skip_when_done_is_a_no_op() {
    let (_src, _dst, mut s) = local_session(&["a.txt"]);
    s.skip();
    assert_eq!(s.skip(), Outcome::Done);
    assert_eq!(s.progress().skipped, 1);
}

#[test]
fn recent_dirs_ordering_drives_suggestions() {
    let (_src, dst, _) = local_session(&[]);
    for d in ["alpha", "beta", "gamma"] {
        fs::create_dir_all(dst.path().join(d)).unwrap();
    }
    let src = tempdir().unwrap();
    let files = make_files(src.path(), &["a.txt", "b.txt"]);
    let mut s = SortSession::from_file_list(
        files,
        Location::local(src.path().into()),
        Location::local(dst.path().into()),
    )
    .unwrap();

    s.move_to("gamma");
    // Most recently used folder should lead the listing.
    assert_eq!(
        s.subdir_listing().first().map(String::as_str),
        Some("gamma")
    );
}

#[test]
fn new_subfolder_appears_in_cached_listing() {
    let (_src, _dst, mut s) = local_session(&["a.txt"]);
    assert!(s.subdir_listing().is_empty());
    s.move_to("fresh");
    assert_eq!(
        crate::suggest::rank_subdirs(&s.subdir_listing(), "fre"),
        ["fresh"]
    );
}

/// Regression: renaming a folder used to leave history pointing at the old
/// path, so undoing a file moved into it failed.
#[test]
fn undo_after_rename_restores_from_renamed_folder() {
    let (src, dst, mut s) = local_session(&["a.txt"]);
    s.move_to("old");
    s.rename_subdir("old", "new").unwrap();

    assert_eq!(s.go_back(), Outcome::Undone);
    assert!(src.path().join("a.txt").exists());
    // The session created the folder, so under its new name it is still
    // recognised and removed once empty.
    assert!(!dst.path().join("new").exists());
    assert!(s.subdir_listing().is_empty());
}

#[test]
fn cross_store_move_and_undo_round_trip() {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    let files = make_files(src.path(), &["a.txt"]);
    let remote = Location {
        store: Arc::new(FakeRemoteStore::healthy()),
        root: dst.path().into(),
    };
    let mut s =
        SortSession::from_file_list(files, Location::local(src.path().into()), remote).unwrap();

    assert!(matches!(s.move_to("pics"), Outcome::Moved { .. }));
    assert!(dst.path().join("pics/a.txt").exists());
    assert!(!src.path().join("a.txt").exists());

    assert_eq!(s.go_back(), Outcome::Undone);
    assert!(src.path().join("a.txt").exists());
    assert!(!dst.path().join("pics/a.txt").exists());
}

#[test]
fn upcoming_lists_following_files_only() {
    let (src, _dst, s) = local_session(&["a.txt", "b.txt", "c.txt"]);
    let next: Vec<PathBuf> = s.upcoming(5).into_iter().map(|(_, p)| p).collect();
    assert_eq!(next, [src.path().join("b.txt"), src.path().join("c.txt")]);
}

#[test]
fn move_to_rejects_folders_outside_the_destination() {
    let (src, _dst, mut s) = local_session(&["a.txt"]);
    for bad in ["/tmp", "../escape", "ok/../../up", ".", ""] {
        assert!(
            matches!(s.move_to(bad), Outcome::MoveError(_)),
            "'{bad}' must be rejected"
        );
    }
    assert!(src.path().join("a.txt").exists());
    assert_eq!(s.index(), 0);
}

#[test]
fn failed_transfer_stays_on_the_file_and_keeps_it_pending() {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    let files = make_files(src.path(), &["a.txt", "b.txt"]);
    let broken_remote = Location {
        store: Arc::new(FakeRemoteStore {
            truncate_uploads_by: 1,
            fail_nested_mkdir: false,
        }),
        root: dst.path().into(),
    };
    let mut s =
        SortSession::from_file_list(files, Location::local(src.path().into()), broken_remote)
            .unwrap();

    assert!(matches!(s.move_to("pics"), Outcome::MoveError(_)));

    assert_eq!(
        s.index(),
        0,
        "must not advance past a file that did not move"
    );
    assert_eq!(s.file_statuses()[0], FileStatus::Pending);
    assert!(src.path().join("a.txt").exists());
}

#[test]
fn skip_keeps_the_move_when_restoring_fails() {
    let (_src, dst, mut s) = local_session(&["a.txt"]);
    assert!(matches!(s.move_to("pics"), Outcome::Moved { .. }));
    s.go_back();
    assert!(matches!(s.move_to("pics"), Outcome::Moved { .. }));
    s.index = 0; // back on the moved file without undoing it
    fs::remove_file(dst.path().join("pics/a.txt")).unwrap();

    assert!(matches!(s.skip(), Outcome::MoveError(_)));

    assert_eq!(s.file_statuses()[0], FileStatus::Moved);
    let p = s.progress();
    assert_eq!((p.index, p.moved, p.skipped), (0, 1, 0));
}

#[test]
fn undo_removes_a_folder_the_session_created() {
    let (_src, dst, mut s) = local_session(&["a.txt"]);
    assert!(matches!(s.move_to("new/deeper"), Outcome::Moved { .. }));
    assert!(dst.path().join("new/deeper/a.txt").exists());

    assert_eq!(s.go_back(), Outcome::Undone);

    assert!(
        !dst.path().join("new").exists(),
        "both created levels removed"
    );
    assert!(s.subdir_listing().is_empty());
}

#[test]
fn undo_keeps_created_folders_that_still_hold_files() {
    let (_src, dst, mut s) = local_session(&["a.txt", "b.txt"]);
    assert!(matches!(s.move_to("pics"), Outcome::Moved { .. }));
    assert!(matches!(s.move_to("pics"), Outcome::Moved { .. }));

    assert_eq!(s.go_back(), Outcome::Undone);
    assert!(
        dst.path().join("pics/a.txt").exists(),
        "a.txt keeps the folder"
    );

    assert_eq!(s.go_back(), Outcome::Undone);
    assert!(!dst.path().join("pics").exists());
}

#[test]
fn undo_never_removes_folders_that_existed_before() {
    let (_src, dst, mut s) = local_session(&["a.txt"]);
    fs::create_dir(dst.path().join("existing")).unwrap();
    s.refresh_subdirs().unwrap();
    assert!(matches!(s.move_to("existing"), Outcome::Moved { .. }));

    assert_eq!(s.go_back(), Outcome::Undone);

    assert!(dst.path().join("existing").is_dir());
}

#[test]
fn failed_nested_create_removes_the_levels_it_made() {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    let files = make_files(src.path(), &["a.txt"]);
    let remote = Location {
        store: Arc::new(FakeRemoteStore {
            fail_nested_mkdir: true,
            ..FakeRemoteStore::healthy()
        }),
        root: dst.path().into(),
    };
    let mut s =
        SortSession::from_file_list(files, Location::local(src.path().into()), remote).unwrap();

    assert!(matches!(s.move_to("photos/bad"), Outcome::MoveError(_)));

    assert!(!dst.path().join("photos").exists(), "partial level removed");
    assert!(src.path().join("a.txt").exists());
}

#[test]
fn rename_refuses_an_existing_name() {
    let (_src, dst, mut s) = local_session(&["a.txt"]);
    fs::create_dir(dst.path().join("old")).unwrap();
    fs::create_dir(dst.path().join("taken")).unwrap();
    s.refresh_subdirs().unwrap();

    let err = s.rename_subdir("old", "taken").unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert!(dst.path().join("old").is_dir(), "nothing was moved");
}

#[test]
fn rename_refuses_names_that_would_move_the_folder() {
    let (_src, dst, mut s) = local_session(&["a.txt"]);
    fs::create_dir_all(dst.path().join("trip")).unwrap();
    fs::create_dir_all(dst.path().join("2025")).unwrap();
    s.refresh_subdirs().unwrap();

    for bad in ["2025/trip", "../trip", "", "/tmp/trip"] {
        let err = s.rename_subdir("trip", bad).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput, "{bad:?}");
    }
    assert!(dst.path().join("trip").is_dir());
}

#[test]
fn rename_allows_a_case_only_change() {
    let (_src, dst, mut s) = local_session(&["a.txt"]);
    fs::create_dir(dst.path().join("Photos")).unwrap();
    s.refresh_subdirs().unwrap();

    s.rename_subdir("Photos", "photos").unwrap();

    assert!(s.subdir_listing().contains(&"photos".to_string()));
    assert!(dst.path().join("photos").is_dir());
}

#[test]
fn move_to_new_refuses_an_existing_folder() {
    let (src, dst, mut s) = local_session(&["a.txt"]);
    fs::create_dir_all(dst.path().join("pics/deep")).unwrap();

    assert_eq!(
        s.move_to_new("pics/deep"),
        Outcome::FolderExists("pics/deep".into())
    );
    assert!(src.path().join("a.txt").exists(), "nothing moved");

    assert!(matches!(s.move_to_new("fresh"), Outcome::Moved { .. }));
    assert!(dst.path().join("fresh/a.txt").exists());
}
