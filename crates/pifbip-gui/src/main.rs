// Release builds on Windows are GUI apps: no console window beside them.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod i18n;
mod preview;
mod recent;
mod theme;
mod video;
mod widgets;
mod worker;

use clap::Parser;
use iced::{Size, window};

use app::{App, Flags};

const WINDOW_SIZE: Size = Size::new(1180.0, 760.0);
const MIN_WINDOW_SIZE: Size = Size::new(900.0, 600.0);

#[derive(Parser)]
#[command(name = "pifbip-gui")]
#[command(about = "Put In Folder By Interactive Prompt — desktop GUI file sorter")]
struct Args {
    /// Source folder: a local path or host:/path over SSH (pick in the GUI otherwise)
    origin: Option<String>,

    /// Destination folder: a local path or host:/path over SSH (pick in the GUI otherwise)
    destination: Option<String>,

    /// How deep to scan source subfolders for files (0=top level only)
    #[arg(short, long)]
    depth: Option<u16>,
}

fn main() -> iced::Result {
    let args = Args::parse();
    let flags = Flags {
        origin: args.origin,
        destination: args.destination,
        depth: args.depth,
        recent_path: recent::default_path(),
    };

    iced::application(move || App::new(flags.clone()), App::update, App::view)
        .title("pifbip")
        .theme(theme::theme())
        .subscription(App::subscription)
        .settings(theme::settings())
        .window(window::Settings {
            size: WINDOW_SIZE,
            min_size: Some(MIN_WINDOW_SIZE),
            ..window::Settings::default()
        })
        .run()
}
