# hnnative

Read Hacker News on an LG webOS TV. Browse stories on the left, follow the discussion on the right, and press **OK** to read an article full screen. No account or API key is needed.

[Install with Homebrew Channel](#install-with-homebrew-channel) · [Download the ARM IPK](https://github.com/danzig666/hnnative/releases/download/v0.13.1/io.github.danzig666.hnnative_0.13.1_arm.ipk) · [Compare fonts](#compare-fonts) · [Remote controls](#controls)

**New in [0.13.1](https://github.com/danzig666/hnnative/releases/tag/v0.13.1)** — Press **Right** to enter the discussion and **Up** or **Down** to highlight a comment. Links you can open appear in soft blue. A count beside the author shows how many links you can open. Press **OK** to open one link directly or choose from several with **Up**, **Down** and **OK**. **Back** returns to your place.

Hacker News item links show the referenced post or comment and its replies in Reader Mode. Press **Left** there for the submitted article and other links. External pages use the same text reader. Some sites block access or require JavaScript.

## Development build 0.14.1

Press **1** or click **Tools**. The download above still points to the latest public release. These features are on main.

| Shortcut | What it does |
| --- | --- |
| **1** | Open Tools from the feed, a discussion or Reader Mode |
| **2** | Collapse the highlighted comment’s replies or expand them again. The author line shows the hidden count |
| **3** | Start or pause hands-free scrolling. Choose one of five speeds in Tools |
| **4** | Enlarge a visible image. Click an image to pick it directly. Back closes it |

**Continue reading.** Open History for up to 200 recently visited stories. Read titles dim when you move away. Returning to a discussion restores the highlighted reply and scroll position when the reply is still present. NEW marks comments with newer IDs than the last loaded discussion you visited. Press Red in the discussion to check for replies. Click blue links directly with the Magic Remote.

**Find something to read.** Search story titles and text or search comments. Choose letters with the arrows and OK, click the on-screen keys or type on a USB keyboard. Green submits and Red deletes a character. Time machine covers yesterday in UTC, the past seven or thirty days, and individual years. Related discussions looks for the same URL. Profile shows the selected author’s biography, karma, submissions and comments. Search results open in Reader Mode. Back returns to the list.

**Customize the feed.** Add a keyword or domain under Keyword filters. Matching titles and hosts disappear from the six live feeds. Select a filter to remove it. Saved and History remain accessible.

**Read comfortably.** Cycle through Charcoal, AMOLED black, Warm sepia and Low-light amber. The toolbar hides after six idle seconds. OLED protection shifts the screen a few pixels each minute and dims it after three idle minutes. Auto-scroll keeps the text visible. You can turn off both display features independently.

**Reader Mode.** Try Wikipedia from Tools for an English-language lookup. Back takes you through the results to the original page. The reader recognizes GitHub READMEs, Wikipedia articles, arXiv abstracts and common technical blog layouts. It colors common code keywords, comments, strings and numbers. Inline images are off by default. Enabling them requests visible HTTPS JPEG and PNG images from their hosts, up to 2 MiB each, subject to decode limits.

| Tools | Search results |
| --- | --- |
| [![Discussion tools](docs/screenshots/tools.png)](docs/screenshots/tools.png) | [![Story search](docs/screenshots/search.png)](docs/screenshots/search.png) |

| Story feed | Threaded discussion |
| --- | --- |
| [![Top stories and automatic discussion preview](docs/screenshots/feed.png)](docs/screenshots/feed.png) | [![A highlighted reply in the discussion](docs/screenshots/thread.png)](docs/screenshots/thread.png) |

Captured in the Windows simulator at 1920 × 1080. Select a screenshot to see it full size.

## Reading fonts

Press **0** or click **Font**. Preview with the arrows, wheel or pointer. Press **OK** or click a family to save your choice everywhere. **Back** cancels. Keyboard users can also press **F**.

![Reading font picker](docs/screenshots/fonts.png)

All 11 fonts work offline. Yellow and Blue adjust text size for the focused view. If your previous fonts differed, the app uses the story-list font and keeps all three sizes. Controls stay in Inter.

### Compare fonts

These screenshots show the same sample article at **114%**. Compare the letter shapes and how many words fit on each line.

| Atkinson Hyperlegible | PT Serif |
| --- | --- |
| [![Reader Mode in Atkinson Hyperlegible](docs/screenshots/atkinson.png)](docs/screenshots/atkinson.png) | [![Reader Mode in PT Serif](docs/screenshots/pt-serif.png)](docs/screenshots/pt-serif.png) |

| Zilla Slab | IBM Plex Mono |
| --- | --- |
| [![Reader Mode in Zilla Slab](docs/screenshots/zilla-slab.png)](docs/screenshots/zilla-slab.png) | [![Reader Mode in IBM Plex Mono](docs/screenshots/ibm-plex-mono.png)](docs/screenshots/ibm-plex-mono.png) |

<details>
<summary>All 11 fonts at full resolution</summary>

| Family | Reader Mode |
| --- | --- |
| Inter (default) | [View full size](docs/screenshots/reader.png) |
| Atkinson Hyperlegible | [View full size](docs/screenshots/atkinson.png) |
| Lato | [View full size](docs/screenshots/lato.png) |
| PT Sans | [View full size](docs/screenshots/pt-sans.png) |
| Barlow | [View full size](docs/screenshots/barlow.png) |
| Alegreya Sans | [View full size](docs/screenshots/alegreya-sans.png) |
| PT Serif | [View full size](docs/screenshots/pt-serif.png) |
| Crimson Text | [View full size](docs/screenshots/crimson-text.png) |
| Zilla Slab | [View full size](docs/screenshots/zilla-slab.png) |
| IBM Plex Mono | [View full size](docs/screenshots/ibm-plex-mono.png) |
| Space Mono | [View full size](docs/screenshots/space-mono.png) |

</details>

The ten additional families come from [Google Fonts](https://github.com/google/fonts/tree/main/ofl). Regular and bold files ship with each family’s [SIL Open Font License notice](crates/app/pkg).

## Reader Mode

Press **OK** on a story to read it full screen. [dom_smoothie](https://github.com/niklak/dom_smoothie) applies a Rust implementation of Mozilla’s Readability approach to separate the article from surrounding site navigation. The app renders paragraphs, section headings, lists, quotations and code in its own dark theme. Text posts use the Hacker News submission directly.

![Reader Mode in Inter at 114%](docs/screenshots/reader.png)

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

The reader estimates reading time and progress. It saves positions for up to 200 URLs. Reopening a closed page fetches it again. Opening an external article contacts its publisher directly. The reader skips scripts and login cookies. Images require opt-in. Extraction is best effort. PDFs, paywalls, pages that depend on JavaScript, and documents over 2 MiB may need the QR fallback.

## Install with Homebrew Channel

If you already added the hnnative repository, refresh the app list and select **Update**. For a first installation, follow these steps.

1. Open **Homebrew Channel → Settings → Add repository**.
2. Enter this URL and save it.

   ```text
   https://github.com/danzig666/hnnative/releases/latest/download/repo.json
   ```

3. Return to the apps list, refresh it, and install **hnnative**.

Keep this repository URL for future releases. Each release includes a package manifest with the IPK size and SHA-256 checksum.

For manual installation, download the ARM IPK from the [latest release](https://github.com/danzig666/hnnative/releases/latest) and install it with your webOS package installer.

Version 0.14.1 was installed and launched on an LG C3. Other models have not been verified.

## Controls

| Remote | Action |
| --- | --- |
| Left / Right | Switch panes. Press Left again from stories for the feeds or Right again from comments for the next top-level comment |
| Channel up / down or Page Up / Down | Page through stories or jump between top-level comments |
| Up / Down or wheel | Browse stories or move the highlight one comment at a time, including nested replies |
| Up from the first story | Focus the feeds. Use Left / Right to choose, then OK or Down to enter |
| 0 / Font | Preview and choose a reading font |
| Yellow / Blue | Decrease / increase reading size. On a keyboard use − and + or F3 and F4 |
| OK | Read the selected story in the left pane. In the discussion, open links only when the highlighted comment has them |
| Hold OK | Show the story QR code |
| Back | Dismiss the QR code, return to stories, or exit from the story list |
| Green or S | Save or remove a bookmark |
| Red or R | Refresh the active feed or discussion |

**Magic Remote edge scrolling** — Rest the pointer near the top or bottom of the screen over the pane you want to scroll. Scrolling starts within 26 pixels of the edge. Move into the outermost four pixels for full speed (14 stories or 24 lines per second). Move back toward the center to stop. This also works in full-screen Reader Mode. Press Right to focus the discussion. An orange outline marks the current comment. Up and Down move between comments, scrolling through long ones in overlapping steps. In Reader Mode they move three lines at a time. Repeated presses adjust the destination as you scroll. The wheel still moves in steps.

At 100% text size the reader fits eight stories and up to 24 lines of discussion. Comments load automatically after you pause on a title. The most recent discussions stay in memory while you browse a feed. Reading positions survive feed changes and restarts. A star marks bookmarks, and OP identifies replies from the person who submitted the story. The orange indicator marks the active pane. A long headline appears in full above the discussion. You can also click a tab, a story, the discussion or the footer controls with the Magic Remote.

Choose from seven text sizes (76% to 166%). Your preferences are stored locally alongside your bookmarks. QR codes always start hidden.

Bookmarks are local story snapshots in saved.json. The library.json file stores recent story and comment IDs, page URLs, reading positions, filters and display preferences locally. It contains no article bodies. Search terms go to Algolia or English Wikipedia when submitted. The TV uses a writable app data directory when available and temporary storage otherwise. On Windows the default is %LOCALAPPDATA%\hnnative.

## GitHub Actions

Open [Build and release webOS](https://github.com/danzig666/hnnative/actions/workflows/webos.yml) and select **Run workflow**. Leave **Publish** unchecked to run the offline tests, compile the ARM IPK, verify its checksum and download the package and Homebrew files as a workflow artifact.

To publish a new version, first update the workspace version, lockfile and appinfo.json on main. Run the workflow from main with **Publish** checked. Enter one change per line in the optional changelog field. The workflow formats changes as bullets and uses commit subjects since the last release if the field is empty. It creates a GitHub release for that version, attaches the IPK and both JSON files, marks it latest and syncs the repository index. Existing tags and releases are protected. A push alone never publishes anything.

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

[Harmonic](https://github.com/SimonHalvdansson/Harmonic-HN) informed the API design. The [Hacker News API](https://github.com/HackerNews/API) supplies ordered IDs and story data in batches of eight. Algolia supplies discussion trees and up to 100 matches per Hacker News search. When no tree is available the app checks Firebase for up to 24 top-level replies. Counts can differ while indexing catches up.

The client logic is in [crates/app/src](crates/app/src). This independent project is unaffiliated with Hacker News, Y Combinator or LG.
