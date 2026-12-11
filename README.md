# hnnative

Read Hacker News on an LG webOS TV with the Magic Remote. Browse Top, New, Best, Ask, Show and Jobs, open threaded discussions, and save stories on your TV. Move through titles on the left and read their comments on the right. Press OK to read a story on the TV or hold OK for a QR code.

The app is read-only and needs no account or API key. It uses Rust, SDL2 and OpenGL ES.

| Story feed | Threaded discussion |
| --- | --- |
| [![Top stories and automatic discussion preview](docs/screenshots/feed.png)](docs/screenshots/feed.png) | [![Jumping to another top-level comment](docs/screenshots/thread.png)](docs/screenshots/thread.png) |

Screenshots from the Windows simulator. Select either image for the full-size view.

## Reading fonts

Press **0** or click **Font** in the footer of the feed or Reader Mode. Use the arrows, wheel or pointer to preview the current headline and a sample paragraph at your reading size. Press **OK** or click a family to save it. **Back** cancels. Keyboard users can also press **F**.

![Previewing PT Serif at 128%](docs/screenshots/fonts.png)

Your choice applies to story titles, comment text and articles. The controls stay in Inter. Font size and family are stored separately on the TV. All 11 families work offline.

| Style | Families |
| --- | --- |
| Sans serif | Inter (default), Atkinson Hyperlegible, Lato, PT Sans, Barlow, Alegreya Sans |
| Serif and slab serif | PT Serif, Crimson Text, Zilla Slab |
| Monospace | IBM Plex Mono, Space Mono |

The ten additional families come from [Google Fonts](https://github.com/google/fonts/tree/main/ofl). Regular and bold files ship with each family’s [SIL Open Font License notice](crates/app/pkg).

## Reader Mode

Press **OK** on a story to read it full screen. [dom_smoothie](https://github.com/niklak/dom_smoothie) applies a Rust implementation of Mozilla’s Readability approach to separate the article from surrounding site navigation. The app renders paragraphs, section headings, lists, quotations and code in its own dark theme. Text posts use the Hacker News submission directly.

![Reader Mode with a sample text post](docs/screenshots/reader.png)

| While reading | Action |
| --- | --- |
| Up / Down or wheel | Scroll |
| Channel up / down | Turn a page |
| 0 / Font | Preview and choose a reading font |
| Yellow / Blue | Shrink or enlarge text |
| Left | Browse article links, then press OK to read one |
| Right | Return to the Hacker News discussion |
| OK | Show the current page’s QR code |
| Red | Retry or refresh the article |
| Back | Close the links list, return from a link, or leave Reader Mode |

The reader estimates reading time and progress. It remembers the last three closed articles and their positions in memory until you quit. Opening an external article contacts its publisher directly. The reader does not load embedded images, execute scripts or send login cookies. Extraction is best effort. PDFs, paywalls, pages that depend on JavaScript, and documents over 2 MiB may need the QR fallback.

## Install with Homebrew Channel

Reader Mode is available in development builds since 0.4.0. The published Homebrew version may have different controls.

1. Open **Homebrew Channel → Settings → Add repository**.
2. Enter this URL and save it.

   ```text
   https://github.com/danzig666/hnnative/releases/latest/download/repo.json
   ```

3. Return to the apps list, refresh it, and install **hnnative**.

Keep this repository URL for future releases. Each release includes a package manifest with the IPK size and SHA-256 checksum.

For manual installation, download the ARM IPK from the [latest release](https://github.com/danzig666/hnnative/releases/latest) and install it with your webOS package installer.

Version 0.8.0 was installed and launched on an LG C3. Other models have not been verified.

## Controls

| Remote | Action |
| --- | --- |
| Left / Right | Switch panes. Press Left again from stories for the feeds or Right again from comments for the next top-level comment |
| Channel up / down or Page Up / Down | Page through stories or jump between top-level comments |
| Up / Down or wheel | Browse stories or scroll the discussion |
| Up from the first story | Focus the feeds. Use Left / Right to choose, then OK or Down to enter |
| 0 / Font | Preview and choose a reading font |
| Yellow / Blue | Decrease / increase reading size. On a keyboard use − and + or F3 and F4 |
| OK / Hold OK | Read the story / show its QR code |
| Back | Dismiss the QR code, return to stories, or exit from the story list |
| Green or S | Save or remove a bookmark |
| Red or R | Refresh the active feed or discussion |

**Magic Remote edge scrolling** — Rest the pointer near the top or bottom of the screen over the pane you want to scroll. Scrolling starts within 26 pixels of the edge. Move into the outermost four pixels for full speed (14 stories or 24 lines per second). Move back toward the center to stop. This also works in full-screen Reader Mode. Up and Down glide one story or three lines in 120 milliseconds. Repeated presses adjust the destination as you scroll. The wheel still moves in steps.

At 100% text size the reader fits eight stories and up to 24 lines of discussion. Comments load automatically after you pause on a title. Return to one of the last four loaded discussions in the same feed to resume reading where you left off. Refreshing the feed or changing feeds clears those positions. A star marks bookmarks, and OP identifies replies from the person who submitted the story. The orange indicator marks the active pane. A long headline appears in full above the discussion. You can also click a tab, a story, the discussion or the footer controls with the Magic Remote.

Choose from seven text sizes (76% to 166%). The app saves the setting immediately alongside your local bookmarks and restores it at launch. QR codes always start hidden.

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

The client logic is in crates/app/src/news.rs, reader.rs, article.rs and reading.rs. This independent project is unaffiliated with Hacker News, Y Combinator or LG.
