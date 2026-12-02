//! Headless GUI tests (iced_test). They render each screen to
//! `target/gui-snapshots/*.png` for visual review against the design
//! scratches, and drive the sorting screen with simulated keyboard input.

use std::fs;
use std::path::{Path, PathBuf};

use iced::keyboard::{Key, key::Named};
use iced::{Element, Size};
use iced_test::Simulator;
use tempfile::{TempDir, tempdir};

use pifbip_core::location::Location;
use pifbip_core::{FileStatus, SortSession};

use super::message::{Endpoint, KeyPress, Message, Mode, SetupMsg, SortMsg};
use super::rename::RENAME_INPUT_ID;
use super::setup::{Probe, SetupForm};
use super::sorting::{PROMPT_ID, PreviewSlot, Sorting};
use super::{App, Flags, done_view, lang_view, setup_view, sorting_view};
use crate::i18n::Lang;
use crate::preview;
use crate::recent::Recent;
use crate::theme;
use crate::worker::{self, SessionOp, SessionRef, Snapshot};

const WINDOW: Size = Size::new(1180.0, 760.0);

fn snapshot_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/gui-snapshots")
}

/// Render `element` and write it as `<name>-<renderer>.png`, replacing any
/// old file (iced_test only writes when the file is missing).
fn render(name: &str, element: Element<'_, Message>) {
    let mut simulator = Simulator::with_size(theme::settings(), WINDOW, element);
    // iced 0.14 decodes images concurrently: the first frame queues the
    // decode, a later frame draws the result.
    let _ = simulator.snapshot(&theme::theme());
    std::thread::sleep(IMAGE_DECODE_WAIT);
    let snapshot = simulator
        .snapshot(&theme::theme())
        .expect("render snapshot");
    remove_old_snapshots(name);
    assert!(
        snapshot
            .matches_image(snapshot_dir().join(name))
            .expect("write snapshot")
    );
}

const IMAGE_DECODE_WAIT: std::time::Duration = std::time::Duration::from_millis(300);

fn remove_old_snapshots(name: &str) {
    let Ok(entries) = fs::read_dir(snapshot_dir()) else {
        return;
    };
    let prefix = format!("{name}-");
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// An 8-bit "landscape" PNG so the preview pane shows a real image.
fn write_pixel_art(path: &Path) {
    const W: u32 = 32;
    const H: u32 = 20;
    let mut rgba = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            let sun = (x as i32 - 23).pow(2) + (y as i32 - 6).pow(2) < 12;
            let hill = y > 12 + ((x as f32 / 4.0).sin() * 2.0) as u32;
            let color = match (sun, hill) {
                (true, _) => [0xFF, 0x3C, 0x00, 0xFF],
                (_, true) => [0x2A, 0x2A, 0x2E, 0xFF],
                _ => [0x14, 0x14, 0x16 + (y as u8) * 3, 0xFF],
            };
            rgba.extend_from_slice(&color);
        }
    }
    let file = fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, W, H);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&rgba)
        .unwrap();
}

/// Origin with photos/notes and a destination with a few folders, two files
/// already sorted, the current file's preview loaded and "vac" typed.
fn sorting_fixture() -> (TempDir, TempDir, Sorting) {
    let src = tempdir().unwrap();
    let dst = tempdir().unwrap();
    for name in [
        "IMG_0041.jpg",
        "IMG_0042.jpg",
        "IMG_0044.jpg",
        "clip_01.mp4",
    ] {
        fs::write(src.path().join(name), b"x").unwrap();
    }
    write_pixel_art(&src.path().join("IMG_0043.png"));
    fs::write(src.path().join("invoice.pdf"), b"%PDF").unwrap();
    for folder in ["vacation-2026", "vacation-2025", "vac-misc", "invoices"] {
        fs::create_dir(dst.path().join(folder)).unwrap();
    }
    let session = SortSession::open(
        Location::local(src.path().into()),
        Location::local(dst.path().into()),
        0,
    )
    .unwrap();
    let session = SessionRef::new(session);
    worker::apply_op(&session, SessionOp::MoveTo("vacation-2026".into())).unwrap();
    worker::apply_op(&session, SessionOp::Skip).unwrap();
    let snapshot = Snapshot::of(&session.lock().unwrap());
    let (mut sorting, _) = Sorting::start(session, snapshot);
    let current = src.path().join("IMG_0043.png");
    let _ = sorting.update(SortMsg::PreviewLoaded(2, Ok(preview::prepare(&current))));
    let _ = sorting.update(SortMsg::InputChanged("vac".into()));
    (src, dst, sorting)
}

/// Setup with both endpoints tested, as in the design scratch.
fn tested_setup_form() -> SetupForm {
    let t = Lang::En.texts();
    let mut form = SetupForm::from_recent(Recent {
        origin: "~/Downloads".into(),
        destination: "nas:/srv/photos/sorted".into(),
        depth: 0,
        lang: Lang::En,
    });
    let _ = form.update(SetupMsg::Tested(Endpoint::Origin, Ok((214, 3))), t);
    let _ = form.update(SetupMsg::Tested(Endpoint::Destination, Ok((0, 37))), t);
    form
}

#[test]
fn setup_screen() {
    let form = tested_setup_form();
    assert_eq!(form.destination.mode, Mode::Ssh);
    assert_eq!(
        form.origin.probe,
        Probe::Ready {
            files: 214,
            folders: 3
        }
    );
    render("1-setup", setup_view::view(&form, Lang::En));
}

#[test]
fn setup_screen_in_portuguese() {
    render(
        "1-setup-pt-br",
        setup_view::view(&tested_setup_form(), Lang::PtBr),
    );
}

#[test]
fn language_screen() {
    render("0-language", lang_view::view(Lang::PtBr));
}

/// The language screen opens first with the remembered language
/// highlighted; arrows switch, Enter confirms, and the choice is saved.
#[test]
fn language_screen_keys_pick_and_remember() {
    let dir = tempdir().unwrap();
    let flags = Flags {
        recent_path: Some(dir.path().join("recent.toml")),
        ..Flags::default()
    };
    let (mut app, _) = App::new(flags.clone());
    assert!(app.choosing_lang);
    assert_eq!(app.lang, Lang::En);

    let _ = app.update(Message::Key(KeyPress::Right));
    let _ = app.update(Message::Key(KeyPress::Enter));
    assert!(!app.choosing_lang);
    assert_eq!(app.lang, Lang::PtBr);

    let (restarted, _) = App::new(flags);
    assert!(restarted.choosing_lang, "shown at every start");
    assert_eq!(restarted.lang, Lang::PtBr, "remembered choice preselected");
}

#[test]
fn error_overlay() {
    let (mut app, _) = App::new(Flags {
        origin: Some("~/Downloads".into()),
        destination: Some("nas:/srv/photos".into()),
        ..Flags::default()
    });
    let _ = app.update(Message::PickLanguage(Lang::En));
    let _ = app.update(Message::Opened(Err(
        "destination: ssh nas: cannot connect (exit status: 255): Permission denied (publickey)."
            .into(),
    )));
    render("2-error-overlay", app.view());
}

#[test]
fn sorting_screen() {
    let (_src, _dst, sorting) = sorting_fixture();
    assert_eq!(
        sorting.suggestions[0], "vacation-2026",
        "recent folder ranks first"
    );
    assert_eq!(
        sorting.snapshot.statuses[..2],
        [FileStatus::Moved, FileStatus::Skipped]
    );
    render("3-sorting", sorting_view::view(&sorting, Lang::En.texts()));
    render(
        "3-sorting-pt-br",
        sorting_view::view(&sorting, Lang::PtBr.texts()),
    );
}

#[test]
fn done_screen() {
    let (_src, _dst, mut sorting) = sorting_fixture();
    for _ in 0..4 {
        let result = worker::apply_op(&sorting.session, SessionOp::Skip);
        let _ = sorting.update(SortMsg::OpDone(result));
    }
    assert!(sorting.snapshot.is_done());
    render(
        "4-done",
        done_view::view(&sorting.snapshot, Lang::En.texts()),
    );
}

/// End to end through the real widgets: focus the prompt, type part of a
/// folder name, press Enter, and the file lands in the selected match.
#[test]
fn typing_a_folder_and_pressing_enter_moves_the_file() {
    let (src, dst, mut sorting) = sorting_fixture();
    let _ = sorting.update(SortMsg::InputChanged(String::new()));

    let messages: Vec<Message> = {
        let mut ui = Simulator::with_size(
            theme::settings(),
            WINDOW,
            sorting_view::view(&sorting, Lang::En.texts()),
        );
        ui.click(PROMPT_ID).expect("prompt is on screen");
        ui.typewrite("2025");
        ui.tap_key(Key::Named(Named::Enter));
        ui.into_messages().collect()
    };

    let mut submitted = false;
    for message in messages {
        match message {
            Message::Sort(SortMsg::Submit) => submitted = true,
            Message::Sort(msg) => drop(sorting.update(msg)),
            _ => {}
        }
    }
    assert!(submitted, "Enter in the prompt must submit");
    let selected = sorting.suggestions[sorting.selected].clone();
    assert_eq!(selected, "vacation-2025");

    let result = worker::apply_op(&sorting.session, SessionOp::MoveTo(selected));
    let _ = sorting.update(SortMsg::OpDone(result));
    assert!(dst.path().join("vacation-2025/IMG_0043.png").exists());
    assert!(!src.path().join("IMG_0043.png").exists());
    assert_eq!(sorting.snapshot.progress.moved, 2);
    assert_eq!(
        sorting.suggestions[0], "vacation-2025",
        "the next file preselects the previous folder"
    );
}

/// Enter only moves to an existing folder; Ctrl+N creates the typed one and
/// refuses an empty name (the session refuses existing folders).
#[test]
fn enter_needs_a_match_and_ctrl_n_creates() {
    let (_src, _dst, mut sorting) = sorting_fixture();
    let status = |s: &Sorting| s.status.clone();
    use super::sorting::Status;

    let _ = sorting.update(SortMsg::InputChanged("zzz".into()));
    let _ = sorting.update(SortMsg::Submit);
    assert_eq!(status(&sorting), Status::NoMatchingFolder);

    let _ = sorting.update(SortMsg::InputChanged("  ".into()));
    let _ = sorting.on_key(KeyPress::CtrlN);
    assert_eq!(status(&sorting), Status::NewFolderUnnamed);

    let _ = sorting.update(SortMsg::InputChanged("brand-new".into()));
    let _ = sorting.on_key(KeyPress::CtrlN);
    assert!(sorting.busy, "a new name starts the move");
}

/// A download that fails after the user already moved on must not replace
/// the new file's preview; a failure for the current file is shown.
#[test]
fn stale_preview_error_is_ignored() {
    let (_src, _dst, mut sorting) = sorting_fixture();
    let current = sorting.snapshot.progress.index;
    let failure =
        |index: usize| SortMsg::PreviewLoaded(index, Err("ssh: connection reset".to_string()));

    let _ = sorting.update(failure(current - 1));
    assert!(matches!(sorting.preview, PreviewSlot::Ready { .. }));

    let _ = sorting.update(failure(current));
    assert!(matches!(sorting.preview, PreviewSlot::Failed(_)));
}

/// Only rows near the viewport are drawn, and the window follows scrolling.
#[test]
fn file_list_draws_only_rows_near_the_viewport() {
    let dst = tempdir().unwrap();
    let files: Vec<PathBuf> = (0..1000)
        .map(|i| PathBuf::from(format!("/in/{i:04}.jpg")))
        .collect();
    let session = SortSession::from_file_list(
        files,
        Location::local("/in".into()),
        Location::local(dst.path().into()),
    )
    .unwrap();
    let session = SessionRef::new(session);
    let snapshot = Snapshot::of(&session.lock().unwrap());
    let (mut sorting, _) = Sorting::start(session, snapshot);
    let row = super::sorting::ROW_HEIGHT;

    let _ = sorting.update(SortMsg::ListScrolled {
        offset: 500.0 * row,
        height: 10.0 * row,
    });
    assert_eq!(sorting.visible_rows(), 480..530);

    let _ = sorting.update(SortMsg::ListScrolled {
        offset: 5000.0 * row, // past the end: clamped to the last screen
        height: 10.0 * row,
    });
    assert_eq!(sorting.visible_rows(), 970..1000);
}

/// Typing while MOVE TO has lost focus still lands in it, case kept.
#[test]
fn unfocused_typing_goes_into_the_prompt() {
    let (_src, _dst, mut sorting) = sorting_fixture();
    let _ = sorting.update(SortMsg::InputChanged(String::new()));

    let _ = sorting.on_key(KeyPress::Letter('v'));
    let _ = sorting.on_key(KeyPress::Letter('a'));
    assert_eq!(sorting.input, "va");
    assert_eq!(sorting.suggestions[0], "vacation-2026");

    let _ = sorting.on_key(KeyPress::Letter('C'));
    assert_eq!(sorting.input, "vaC", "typed case is kept");
}

/// Esc while sorting, and N (any case) on the Done screen, return to setup.
#[test]
fn escape_and_new_session_return_to_setup() {
    let (mut app, _) = App::new(Flags::default());
    let _ = app.update(Message::PickLanguage(Lang::En));
    let (_src, _dst, sorting) = sorting_fixture();
    app.sorting = Some(sorting);
    let _ = app.update(Message::Key(KeyPress::Escape));
    assert!(app.sorting.is_none(), "Esc must leave the sorting screen");

    let (_src, _dst, mut sorting) = sorting_fixture();
    for _ in 0..4 {
        let result = worker::apply_op(&sorting.session, SessionOp::Skip);
        let _ = sorting.update(SortMsg::OpDone(result));
    }
    app.sorting = Some(sorting);
    let _ = app.update(Message::Key(KeyPress::Letter('N')));
    assert!(app.sorting.is_none(), "N on the Done screen starts over");
}

/// Selecting past the visible suggestions scrolls the window with it.
#[test]
fn suggestion_window_follows_the_selection() {
    let (_src, _dst, mut sorting) = sorting_fixture();
    sorting.suggestions = (0..12).map(|i| format!("folder-{i:02}")).collect();
    assert_eq!(sorting.suggestion_window(), 0..5);

    for _ in 0..6 {
        let _ = sorting.on_key(KeyPress::Down);
    }
    assert_eq!(sorting.selected, 6);
    assert_eq!(sorting.suggestion_window(), 2..7);

    sorting.suggestions.truncate(3);
    sorting.selected = 0;
    assert_eq!(sorting.suggestion_window(), 0..3);
}

/// Ctrl+R opens the dialog on the highlighted folder; typing the new name
/// through the real widget and pressing Enter renames it on disk, and the
/// prompt follows the new name.
#[test]
fn ctrl_r_renames_the_selected_folder() {
    let (_src, dst, mut sorting) = sorting_fixture();
    let _ = sorting.on_key(KeyPress::Down); // "vac" → vacation-2025
    let selected = sorting.suggestions[sorting.selected].clone();
    let _ = sorting.on_key(KeyPress::CtrlR);
    assert_eq!(sorting.rename.as_ref().unwrap().current, selected);
    render("5-rename", sorting_view::view(&sorting, Lang::En.texts()));

    let _ = sorting.update(SortMsg::RenameInput(String::new()));
    let messages: Vec<Message> = {
        let mut ui = Simulator::with_size(
            theme::settings(),
            WINDOW,
            sorting_view::view(&sorting, Lang::En.texts()),
        );
        ui.click(RENAME_INPUT_ID)
            .expect("rename input is on screen");
        ui.typewrite("trip-2025");
        ui.tap_key(Key::Named(Named::Enter));
        ui.into_messages().collect()
    };
    let mut submitted = false;
    for message in messages {
        match message {
            Message::Sort(SortMsg::SubmitRename) => submitted = true,
            Message::Sort(msg) => drop(sorting.update(msg)),
            _ => {}
        }
    }
    assert!(submitted, "Enter in the dialog must submit");

    let result = worker::rename_now(&sorting.session, &selected, "trip-2025");
    let _ = sorting.update(SortMsg::Renamed(result));
    assert!(sorting.rename.is_none(), "dialog closes after a rename");
    assert!(dst.path().join("trip-2025").is_dir());
    assert!(!dst.path().join(&selected).exists());
    assert!(sorting.snapshot.listing.contains(&"trip-2025".to_string()));
}

/// A refused name keeps the dialog open with the reason; Esc closes it
/// without leaving the sorting screen, and Ctrl+R with nothing selected
/// only explains why.
#[test]
fn rename_errors_stay_in_the_dialog() {
    let (mut app, _) = App::new(Flags::default());
    let _ = app.update(Message::PickLanguage(Lang::En));
    let (_src, dst, mut sorting) = sorting_fixture();
    let _ = sorting.on_key(KeyPress::CtrlR);
    let current = sorting.rename.as_ref().unwrap().current.clone();
    let result = worker::rename_now(&sorting.session, &current, "invoices");
    let _ = sorting.update(SortMsg::Renamed(result));
    let dialog = sorting.rename.as_ref().expect("dialog stays open");
    assert!(dialog.error.as_deref().unwrap().contains("already exists"));
    assert!(dst.path().join(&current).is_dir());

    app.sorting = Some(sorting);
    let _ = app.update(Message::Key(KeyPress::Escape));
    let sorting = app.sorting.as_mut().expect("Esc only closes the dialog");
    assert!(sorting.rename.is_none());

    let _ = sorting.update(SortMsg::InputChanged("zzz-no-match".into()));
    let _ = sorting.on_key(KeyPress::CtrlR);
    assert!(sorting.rename.is_none());
    assert_eq!(sorting.status, super::sorting::Status::NothingToRename);
}

/// While a rename runs the dialog is frozen: Esc and typing are ignored, and
/// the result reports the name that was actually sent.
#[test]
fn rename_dialog_freezes_while_renaming() {
    let (_src, dst, mut sorting) = sorting_fixture();
    let _ = sorting.on_key(KeyPress::CtrlR);
    let current = sorting.rename.as_ref().unwrap().current.clone();
    let _ = sorting.update(SortMsg::RenameInput("trip".into()));
    let _ = sorting.update(SortMsg::SubmitRename);

    let _ = sorting.on_key(KeyPress::Letter('x'));
    let _ = sorting.on_key(KeyPress::Escape);
    let dialog = sorting.rename.as_ref().expect("Esc ignored while renaming");
    assert_eq!(dialog.input, "trip", "typing ignored while renaming");

    let result = worker::rename_now(&sorting.session, &current, "trip");
    let _ = sorting.update(SortMsg::Renamed(result));
    assert!(dst.path().join("trip").is_dir());
    assert_eq!(
        sorting.status,
        super::sorting::Status::Renamed {
            from: current,
            to: "trip".into()
        }
    );
}

/// Ctrl+N onto an existing folder is refused by the session and explained.
#[test]
fn ctrl_n_onto_an_existing_folder_is_refused() {
    let (src, _dst, mut sorting) = sorting_fixture();
    let _ = sorting.update(SortMsg::InputChanged("invoices".into()));
    let result = worker::apply_op(&sorting.session, SessionOp::MoveToNew("invoices".into()));
    let _ = sorting.update(SortMsg::OpDone(result));
    assert_eq!(
        sorting.status,
        super::sorting::Status::Done(pifbip_core::Outcome::FolderExists("invoices".into()))
    );
    assert!(src.path().join("IMG_0043.png").exists());
    assert_eq!(sorting.input, "invoices", "typed text kept to fix it");
}

/// Space on an empty prompt skips (typed or with the prompt unfocused);
/// inside a name it is just a space.
#[test]
fn space_on_an_empty_prompt_skips() {
    let (_src, _dst, mut sorting) = sorting_fixture();
    let _ = sorting.update(SortMsg::InputChanged("my".into()));
    let _ = sorting.update(SortMsg::InputChanged("my ".into()));
    assert_eq!(sorting.input, "my ");
    assert!(!sorting.busy);

    let _ = sorting.update(SortMsg::InputChanged(String::new()));
    let _ = sorting.update(SortMsg::InputChanged(" ".into()));
    assert!(sorting.busy, "space on an empty prompt starts a skip");
    assert_eq!(sorting.input, "", "the space is not typed");

    let (_src, _dst, mut sorting) = sorting_fixture();
    let _ = sorting.update(SortMsg::InputChanged(String::new()));
    let _ = sorting.on_key(KeyPress::Letter(' '));
    assert!(sorting.busy, "unfocused space skips too");
}
