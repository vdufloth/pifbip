# pifbip — Put In Folder By Interactive Prompt

Fast bulk file sorting when there's no pattern and you need to decide manually.

For each file in the source folder, pifbip shows the filename and a preview, then prompts you to type a destination subfolder. As you type, existing folder names appear as fuzzy autocomplete suggestions. The file is moved instantly and the next one loads.

pifbip ships as two front-ends over a shared core (`pifbip-core`):

- **`pifbip-cli`** — the terminal experience shown below.
- **`pifbip-gui`** — a deep-dark, 8-bit styled desktop window (built with [iced](https://iced.rs)): the file list on the left, a full-resolution preview of images, video, PDFs and text on the right, and a "move to" prompt with fuzzy autocomplete. Origin and destination can each be a local folder **or a folder on another machine over SSH**.

![demo](demo/demo.gif)

## Previews

- **Images** (jpg, png, gif, webp, bmp, etc.) — rendered directly in the terminal (kitty, sixel, or Unicode half-blocks)
- **Text files** (txt, md, csv, json, py, etc.) — first 10 and last 10 lines
- **Other files** — name, size, and MIME type

## Requirements

- Rust toolchain (for building; `mise install` sets it up from `mise.toml`)
- Optional: `chafa` (sharper terminal images), `ffmpeg` (GUI video preview), `pdftoppm` from poppler-utils (PDF preview)
- For SSH locations: the system `ssh` client with key or ssh-agent authentication

## Installation

```bash
cargo build --release      # or: mise run build
```

This produces both binaries: `target/release/pifbip-cli` and `target/release/pifbip-gui`. Copy either anywhere on your PATH.

## Usage

### CLI

```bash
pifbip-cli <source> <destination> [options]
```

### Options

| Flag | Description |
|---|---|
| `-d`, `--depth N` | How many levels deep to scan source subfolders for files. `0` (default) = only top-level files, `1` = include one level of subfolders, etc. |
| `--image-mode MODE` | Image preview mode: `auto` (default), `chafa`, or `viuer`. `auto` uses chafa if available, otherwise viuer. For full-resolution previews use `pifbip-gui`. |
| `-h`, `--help` | Show help message and exit |

### Examples

```bash
# Sort files from Downloads into organized folders
pifbip-cli ~/Downloads ~/Sorted

# Include files from subfolders one level deep
pifbip-cli ~/Downloads ~/Sorted -d 1

# Scan all nested subfolders up to 3 levels
pifbip-cli ~/Downloads ~/Sorted -d 3
```

### Controls

- Type a folder name and press **Enter** to move the file there (created if it doesn't exist)
- **Tab** to accept the selected autocomplete suggestion
- **Up/Down** arrows to navigate suggestions (list uses full terminal height)
- **Left** arrow to go back to the previous file (undoes the move)
- **Right** arrow or empty **Enter** to skip a file
- **Ctrl+R** to rename the selected folder
- Press **Ctrl+C** or **Esc** to quit at any time

### Smart sorting

Recently used folders appear first in the suggestion list, so folders you're actively sorting into stay at the top.

### GUI

```bash
# Launch and fill in the setup screen
pifbip-gui                                   # or: mise run gui

# …or pre-fill origin/destination (either may be remote)
pifbip-gui ~/Downloads nas:/srv/photos/sorted -d 1
```

0. **Language** — pick **English** or **Português (Brasil)** with ←/→ and Enter (or click a flag). Shown at every start with your last choice preselected; the flag at the top left of setup reopens it.
1. **Setup** — choose the origin and destination. Each has a **LOCAL / SSH** toggle; typing `host:/path` switches to SSH automatically. **TEST** connects and counts files and folders; **BROWSE** opens the native folder picker (local only). The last values and the language are remembered in `~/.config/pifbip/recent.toml`.
2. **Sorting** — the file list is on the left (moved/skipped files dimmed, current file marked ▶), the preview on the right. Type in the **MOVE TO** prompt to filter the destination folders.
3. **Done** — totals, with **BACK** to revisit the last file, **NEW SESSION**, or **QUIT**.

| Key | Action |
|---|---|
| **Enter** | Move to the selected folder. On each new file the previous folder is preselected, so Enter alone repeats the last move |
| **Ctrl+N** | Create the typed folder and move there (refused if empty or the folder already exists) |
| **Tab** | Complete the highlighted suggestion |
| **↑ / ↓** | Select a suggestion |
| **Ctrl+Space** or **→** (empty prompt) | Skip |
| **Ctrl+Z** or **←** (empty prompt) | Back one file, undoing its move |
| **Ctrl+R** | Rename the highlighted destination folder: a dialog shows its current name with an edit for the new one (Enter renames, Esc cancels) |
| **Esc** | Return to the setup screen |
| any letter | Typed into **MOVE TO**, even if it lost focus |

The **×** at the top right of every screen quits.

### SSH locations

Use scp-style `host:/path`, `user@host:/path`, or any alias from `~/.ssh/config` (`nas:photos` is relative to the remote home). pifbip drives your system `ssh` over a single multiplexed connection, so config aliases, ssh-agent, `known_hosts` and ProxyJump behave as in your terminal. Password prompts are not supported; use keys or an agent.

Moves within one machine are a plain rename. Moves between machines copy the file, verify its size, and only then delete the original, so an interrupted transfer never loses a file. Remote previews are downloaded to `~/.cache/pifbip/` (the next three files are prefetched) and removed when the session ends. The remote side needs a POSIX shell with `find`, `mv`, `mkdir`, `cat` and `wc`.

## Releasing

Releases are cut from `master` by [release-please](https://github.com/googleapis/release-please):

- PRs are squash-merged, and each PR title is a [Conventional Commit](https://www.conventionalcommits.org/) (`feat: …` → minor, `fix: …` → patch, `feat!: …` → major; `docs:`, `ci:`, `chore:` … don't release). The **PR title** check enforces this.
- release-please keeps a `chore(master): release X.Y.Z` PR open with the version bump (`Cargo.toml`, `Cargo.lock`) and `CHANGELOG.md`. Merging it tags `vX.Y.Z` and publishes a GitHub Release. GitHub runs no checks on PRs opened by Actions, so an admin merges it past the branch rules (**Merge without waiting for requirements**, or `gh pr merge <n> --squash --admin`).
- The release workflow then attaches self-contained `pifbip-gui` downloads: `pifbip-gui-vX.Y.Z-linux-x86_64.tar.gz` (built on Ubuntu 22.04; runs on desktops with glibc 2.35+, Wayland or X11, libxkbcommon and Vulkan or OpenGL drivers, which desktop distributions ship) and `pifbip-gui-vX.Y.Z-windows-x86_64.zip` (static C runtime), each with a `.sha256`.

On Windows, SSH locations are not supported yet (Windows' OpenSSH has no connection multiplexing); local folders work. PDF and video previews need `pdftoppm` and `ffmpeg` on the `PATH`.

## Testing

```bash
cargo test            # or: mise run test  (fmt check + clippy + tests, same as CI)
```

This runs the Rust unit tests, an end-to-end interactive CLI scenario defined in `tests/scenarios/demo.toml`, and headless GUI tests that drive the sorting screen with simulated keystrokes. `mise run snapshots` renders every GUI screen to `target/gui-snapshots/*.png` for visual review.

Live SSH tests are skipped unless you point them at a host reachable with key auth that shares this machine's filesystem (e.g. `localhost`):

```bash
PIFBIP_SSH_TEST_HOST=localhost cargo test -p pifbip-core --test ssh_store
```
The `demo/demo.tape` file remains the recorded demo script for VHS.

## Demo

A `demo/` folder is included with sample source files. After sorting, run the restore script to reset:

```bash
./demo/restore.sh
```

To re-record the demo GIF (requires [VHS](https://github.com/charmbracelet/vhs)):

```bash
./demo/restore.sh
vhs demo/demo.tape
```
