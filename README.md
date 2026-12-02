# pifbip — Put In Folder By Interactive Prompt

**English** · [Português (Brasil)](README.pt-BR.md)

Fast bulk file sorting when there's no pattern and you have to decide file by file.

pifbip shows each file in a source folder with a preview and asks where it goes. Type a few letters and the existing destination folders are filtered as you type. Press Enter, the file is moved, and the next one loads. Origin and destination can each be a local folder **or a folder on another machine over SSH**.

![pifbip GUI demo](https://raw.githubusercontent.com/vdufloth/pifbip/master/demo/gui-demo.gif)

pifbip comes in two front-ends over a shared core (`pifbip-core`):

- **`pifbip-gui`**: a deep-dark, 8-bit styled desktop window (built with [iced](https://iced.rs)). It shows the file list, a full-resolution preview of images, videos, PDFs and text, and a keyboard-driven "move to" prompt. Available in English and Brazilian Portuguese.
- **`pifbip-cli`**: the same workflow inside a terminal, with image previews drawn in the terminal ([see below](#cli)).

## Install

### Download (GUI)

Ready-to-run builds of `pifbip-gui` are attached to every [GitHub release](https://github.com/vdufloth/pifbip/releases/latest). Set `V` to the version shown there.

**Linux (x86_64)**

```bash
V=1.1.0  # x-release-please-version
base=https://github.com/vdufloth/pifbip/releases/download/v$V
curl -fLO "$base/pifbip-gui-v$V-linux-x86_64.tar.gz" -fLO "$base/pifbip-gui-v$V-linux-x86_64.tar.gz.sha256"
sha256sum -c "pifbip-gui-v$V-linux-x86_64.tar.gz.sha256"
tar xzf "pifbip-gui-v$V-linux-x86_64.tar.gz"
install -Dm755 "pifbip-gui-v$V-linux-x86_64/pifbip-gui" ~/.local/bin/pifbip-gui
```

Make sure `~/.local/bin` is on your `PATH`. The binary runs on desktop distributions with glibc 2.35 or newer (Ubuntu 22.04+, Debian 12+, Fedora 36+, current Arch…), on Wayland or X11, and needs libxkbcommon and Vulkan or OpenGL drivers, which desktop distributions ship.

**Windows (x86_64)**

1. Download `pifbip-gui-vX.Y.Z-windows-x86_64.zip` from the release page.
2. Optionally verify it in PowerShell: `(Get-FileHash .\pifbip-gui-vX.Y.Z-windows-x86_64.zip).Hash` must match the hash in the `.sha256` file (ignoring case).
3. Extract it and run `pifbip-gui.exe`. SmartScreen may warn about an unsigned app: choose **More info → Run anyway**.

On Windows, local folders work; SSH locations are not supported yet (Windows' OpenSSH has no connection multiplexing).

**Optional tools** for richer previews, looked up on the `PATH`:

- `ffmpeg`: video previews.
- `pdftoppm` (poppler-utils): PDF previews.

### Build from source

Requires a Rust toolchain (`mise install` sets it up from `mise.toml`).

```bash
cargo build --release      # or: mise run build
```

This produces both binaries, `target/release/pifbip-gui` and `target/release/pifbip-cli`; copy either onto your `PATH`. To run the GUI straight from the checkout: `mise run gui`.

## GUI

```bash
pifbip-gui                                   # fill in the setup screen
pifbip-gui ~/Downloads ~/Sorted              # …or pre-fill origin and destination
pifbip-gui ~/Downloads nas:/srv/photos -d 1  # either side may be remote
```

0. **Language**: pick **English** or **Português (Brasil)** with ←/→ and Enter (or click a flag). It is shown at every start with your last choice preselected; the flag at the top left of setup reopens it.
1. **Setup**: choose the origin and destination. Each has a **LOCAL / SSH** toggle, and typing `host:/path` switches to SSH automatically. **TEST** connects and counts files and folders; **BROWSE** opens the native folder picker (local only). **Depth** sets how many levels of origin subfolders are scanned. The last values and the language are remembered in `~/.config/pifbip/recent.toml` (`%APPDATA%\pifbip\recent.toml` on Windows).
2. **Sorting**: the file list is on the left (moved and skipped files dimmed, the current file marked ▶), the preview on the right. Type in the **MOVE TO** prompt to filter the destination folders; recently used folders come first.
3. **Done**: totals, with **BACK** to revisit the last file, **NEW SESSION**, or **QUIT**.

Everything on the sorting screen is done from the keyboard:

| Key | Action |
|---|---|
| **Enter** | Move to the highlighted folder. On each new file the previous folder is highlighted, so Enter alone repeats the last move |
| **Ctrl+N** | Create the typed folder and move there (refused if the prompt is empty or the folder already exists) |
| **Tab** | Complete the highlighted suggestion |
| **↑ / ↓** | Highlight a suggestion |
| **Space** or **→** (empty prompt) | Skip the file |
| **Ctrl+Z** or **←** (empty prompt) | Back one file, undoing its move (a folder that move created is removed once empty) |
| **Ctrl+R** | Rename the highlighted destination folder: a dialog opens with its name ready to edit (Enter saves, Esc cancels) |
| **Esc** | Return to the setup screen. Moves already made stay; the undo history is cleared |
| any letter | Typed into **MOVE TO**, even if it lost focus |

The **×** at the top right of every screen quits.

### Previews

- **Images** (jpg, png, gif, webp, bmp…): full resolution, fitted to the pane.
- **Videos**: played in the pane at their own aspect ratio (needs `ffmpeg`).
- **PDFs**: the first page (needs `pdftoppm`).
- **Text files** (txt, md, csv, json, source code…): the beginning of the file.
- **Anything else**: name, size and MIME type.

### SSH locations

Use scp-style `host:/path`, `user@host:/path`, or any alias from `~/.ssh/config` (`nas:photos` is relative to the remote home). pifbip drives your system `ssh` over a single multiplexed connection, so config aliases, ssh-agent, `known_hosts` and ProxyJump behave as in your terminal. Password prompts are not supported; use keys or an agent.

Moves within one machine are a plain rename. Moves between machines copy the file, verify its size, and only then delete the original, so an interrupted transfer never loses a file. Remote previews are downloaded to `~/.cache/pifbip/` (the next three files are prefetched) and removed when the session ends. The remote side needs a POSIX shell with `find`, `mv`, `mkdir`, `cat` and `wc`.

## CLI

![pifbip CLI demo](https://raw.githubusercontent.com/vdufloth/pifbip/master/demo/demo.gif)

```bash
pifbip-cli <source> <destination> [options]
```

| Flag | Description |
|---|---|
| `-d`, `--depth N` | How many levels deep to scan source subfolders for files. `0` (default) = only top-level files, `1` = include one level of subfolders, etc. |
| `--image-mode MODE` | Image preview mode: `auto` (default), `chafa`, or `viuer`. `auto` uses chafa if available, otherwise viuer. For full-resolution previews use `pifbip-gui`. |
| `-h`, `--help` | Show help and exit |

```bash
pifbip-cli ~/Downloads ~/Sorted         # sort the top-level files of Downloads
pifbip-cli ~/Downloads ~/Sorted -d 1    # include one level of subfolders
```

Controls:

- Type a folder name and press **Enter** to move the file there (created if it doesn't exist).
- **Tab** accepts the highlighted suggestion; **↑/↓** move through the suggestions, recently used folders first.
- **←** (empty prompt) goes back to the previous file, undoing its move.
- **→** or **Enter** (empty prompt) skips the file.
- **Ctrl+R** renames the highlighted folder.
- **Ctrl+C** or **Esc** quits.

Previews in the terminal: images (kitty graphics, sixel, or Unicode half-blocks; installing `chafa` gives sharper results), the first and last 10 lines of text files, and name, size and MIME type for anything else.

## Development

### Testing

```bash
cargo test            # or: mise run test  (fmt check + clippy + tests, same as CI)
```

This runs the Rust unit tests, an end-to-end interactive CLI scenario defined in `tests/scenarios/demo.toml`, and headless GUI tests that drive the sorting screen with simulated keystrokes. `mise run snapshots` renders every GUI screen to `target/gui-snapshots/*.png` for visual review.

Live SSH tests are skipped unless you point them at a host reachable with key auth that shares this machine's filesystem (e.g. `localhost`):

```bash
PIFBIP_SSH_TEST_HOST=localhost cargo test -p pifbip-core --test ssh_store
```

### Demo files

`demo/source` holds sample files to sort into `demo/destination`; `./demo/restore.sh` puts them back afterwards. The CLI GIF is recorded with [VHS](https://github.com/charmbracelet/vhs) (`./demo/restore.sh && vhs demo/demo.tape`). The GUI GIF is a screen recording of `pifbip-gui` converted with `ffmpeg`.

### Releasing

Releases are cut from `master` by [release-please](https://github.com/googleapis/release-please):

- PRs are squash-merged, and each PR title is a [Conventional Commit](https://www.conventionalcommits.org/) (`feat: …` → minor, `fix: …` → patch, `feat!: …` → major; `docs:`, `ci:`, `chore:` … don't release). The **PR title** check enforces this.
- release-please keeps a `chore(master): release X.Y.Z` PR open with the version bump (`Cargo.toml`, `Cargo.lock`) and `CHANGELOG.md`. Merging it tags `vX.Y.Z` and publishes a GitHub Release. GitHub runs no checks on PRs opened by Actions, so an admin merges it past the branch rules (**Merge without waiting for requirements**, or `gh pr merge <n> --squash --admin`).
- The release workflow then attaches the self-contained `pifbip-gui` downloads: a Linux `.tar.gz` built on Ubuntu 22.04 and a Windows `.zip` with a static C runtime, each with a `.sha256` and both READMEs.

## License

[MIT](LICENSE)
