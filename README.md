# hnnative

Read Hacker News on an LG webOS TV with the Magic Remote. Browse Top, New, Best, Ask, Show and Jobs, open threaded discussions, and save stories on your TV. Scan the QR code next to a story to read the article on your phone.

The app is read-only and needs no account or API key. It uses Rust, SDL2 and OpenGL ES.

| Story feed | Threaded discussion |
| --- | --- |
| [![Top stories with points, comments and a QR code](docs/screenshots/feed.png)](docs/screenshots/feed.png) | [![Story details and indented replies](docs/screenshots/thread.png)](docs/screenshots/thread.png) |

Screenshots from the Windows simulator. Select either image for the full-size view.

## Install with Homebrew Channel

1. Open **Homebrew Channel → Settings → Add repository**.
2. Enter this URL and save it.

   ```text
   https://github.com/danzig666/hnnative/releases/latest/download/repo.json
   ```

3. Return to the apps list, refresh it, and install **hnnative**.

Keep this repository URL for future releases. Each release includes a package manifest with the IPK size and SHA-256 checksum.

For manual installation, download the ARM IPK from the [latest release](https://github.com/danzig666/hnnative/releases/latest) and install it with your webOS package installer.

Version 0.1.0 was installed and launched on an LG C3. Other models have not been verified.

## Controls

| Remote | Action |
| --- | --- |
| Left / Right | Switch among Top, New, Best, Ask, Show, Jobs and Saved |
| Up / Down or wheel | Change story or scroll comments |
| OK | Open discussion or page down |
| Back | Return to stories or close the reader |
| Green or S | Save or remove a bookmark |
| Red or R | Reload the current feed or thread |

Point at a story to preview it and click to read comments. Scan the QR code to open the linked page on your phone. Text posts appear above their comments. Links inside comments are displayed as plain text.

Bookmarks are local story snapshots in saved.json. The TV uses a writable app data directory when available and temporary storage otherwise. On Windows the default is %LOCALAPPDATA%\hnnative.

## Build and test

Use Rust stable, MSVC build tools and Python with ziglang 0.13.0 on Windows. The simulator dependency script downloads and verifies SDL2 and SDL2_ttf.

```powershell
rustup target add armv7-unknown-linux-gnueabi
python -m pip install ziglang==0.13.0
./tools/fetch-sim-deps.ps1
cargo test -p hnnative-app --features sim -- --include-ignored
cargo xtask sim
cargo xtask ipk
```

The live test needs internet access. Omit `-- --include-ignored` for offline tests. The simulator accepts automation commands on localhost port 47839. Run `cargo xtask sim-key down ok` from a second shell.

## Implementation and credits

The shell, simulator, packaging, vendored plx-native renderer and fonts derive from [rdtnative](https://github.com/danzig666/rdtnative/tree/f7d909134be8100a7ab7b49dac81e35185dcbc2f). See LICENSE, vendor/plx/VENDORED.md and the font notices in crates/app/pkg. Licensed under GPL-3.0-or-later.

[Harmonic](https://github.com/SimonHalvdansson/Harmonic-HN) informed the API design. The [Hacker News API](https://github.com/HackerNews/API) supplies ordered IDs and story data in batches of eight. Algolia supplies discussion trees. When no tree is available the app checks Firebase for up to 24 top-level replies. Counts can differ while indexing catches up.

The client logic is in crates/app/src/news.rs and reader.rs. This independent project is unaffiliated with Hacker News, Y Combinator or LG.

