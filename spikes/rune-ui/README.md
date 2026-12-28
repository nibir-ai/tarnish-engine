# Tarnished with Rune

This branch experiments with a second Linux window around the existing Tarnished renderer. The primary browser still builds from the repository root. This directory has its own Cargo workspace and lockfile. It does not install anything, register a desktop entry or read the normal profile.

![Two tabs with the original landscape in the Rune window](screenshots/home.png)

## Linux results

Tested on CachyOS Linux with Rust 1.101.0, Intel UHD Graphics 730 and isolated Weston sessions. Rune reported wgpu Vulkan presentation on both native Wayland and XWayland with Weston's GL renderer. The software compositor also exercised Rune's CPU fallback. The first Wayland build repeatedly requested resizes while idle. Measuring the drawn content area eliminated that behavior in both Wayland retests. Enabling Rune's SVG feature restored the colors in the tab emblem.

- [Native Wayland window](screenshots/wayland.png) shows the original artwork and Rune's title bar. The remaining captures and input checks used XWayland. A physical display, touchpad, IME and non-integer scaling remain untested.
- Opening, switching and closing tabs, entering an address, and using Back, Forward and Reload worked. The loopback server received the expected requests. Clicking the [bundled JavaScript button](screenshots/javascript.png) added a paragraph. The sample mentions an inspector, which this prototype omits.
- The page [accepted a query](screenshots/typing.png) and [echoed it](screenshots/received.png). I verified both Enter and clicking Search, followed an archive link, [scrolled](screenshots/scrolled.png) and resized the window. General DOM typing remains unsupported.

### Timings

Two runs of the local demo in an 1100 × 760 release window, 1× scale, accelerated XWayland. Each 1100 × 676 page frame carried 2,974,400 RGBA bytes plus metadata. The table pools [run 1](run-1.csv) and [run 2](run-2.csv). Times are in milliseconds.

| Measurement | Count | Median | 95th percentile | Worst |
| --- | ---: | ---: | ---: | ---: |
| Key injection to wider text in the field | 54 | 5.80 | 11.52 | 66.17 |
| Wheel injection to changed page pixels | 60 | 17.32 | 19.31 | 612.56 |
| Scroll request to renderer reply in the UI | 60 | 2.74 | 3.39 | 4.07 |
| Scroll request to Rune's drawn callback | 60 | 4.68 | 7.80 | 8.04 |

The test used XTEST to type `tarnished` three times and alternate 30 single wheel steps per run. It sampled the X root image with roughly 1 ms between reads, checking text width in the field and changed pixels in a fixed patch of the list. These timings include input delivery and pixel readback. They do not measure monitor scanout. The two internal timings start later, at the scroll request, and overlap. The drawn callback can precede presentation.

The first key took 66 ms and 52 ms respectively. One wheel step in run 1 took 613 ms to appear, despite an internal drawn callback under 7 ms. Its cause is unresolved. Run 2 peaked at 20 ms for scrolling. These small samples cover isolated events on a simple page. They cannot establish smooth continuous scrolling or a speedup over egui.

### Build and size

- Starting with an empty target directory and cached sources, the offline release build with eight jobs took about 5 min 53 s of combined command time. The first process stopped after about 3 min 43 s. The locked retry rebuilt unfinished dependencies and completed in 2 min 10 s. This includes repeated work. A separate release rebuild after touching only `src/window.rs` took 8.03 s.
- Stripped release executables measured 73,631,304 bytes (70.2 MiB) for the spike and 48,648,376 bytes (46.4 MiB) for the current browser. These include the renderer. The prototype has fewer features, so the 23.8 MiB difference is specific to these builds.
- `cargo test --release --locked` passed 16 tests in the spike, mostly reused module tests. The root workspace passed 102 tests plus the separate local grid reference. Window checks were external to the Rust suite.

## Run

From the repository root, use a Rust toolchain with edition 2024 support, Linux desktop fonts, libxkbcommon and a Wayland or X11 session.

```sh
cd spikes/rune-ui
cargo build --release --locked -j4
./target/release/tarnished-rune
```

Use the address bar for a URL, a local file or a search. Ctrl+L focuses it. Ctrl+T opens a tab, Ctrl+W closes a secondary tab, and Ctrl+R reloads. Open `about:tarnish` to try the existing bundled JavaScript button. Remote scripts remain disabled.

For a repeatable form and scroll test, run `python3 demo.py` in this directory. The fixture listens only on loopback. Launch the browser in another terminal in the same directory.

```sh
TARNISHED_TIMINGS=1 TARNISHED_URL=http://127.0.0.1:39478/ ./target/release/tarnished-rune
```

Click the search field, type a short query and press Enter. The server echoes the submitted value. Use test text only, since the query appears in the URL and local server log. Click the archive link, try Back, Forward and Reload, then scroll. Stop the fixture with Ctrl+C.

## Integration boundary

- [Window](src/window.rs) builds the tab strip, controls, address editor and page area with Rune. It uses Tarnished’s existing palette, SVG emblem and landscape. The small [new-tab document](src/start.html) is real HTML rendered by Tarnished.
- [Navigation](src/main.rs) keeps an in-memory list of up to six tabs and one live renderer. Selecting another tab reopens its URL. Unsubmitted edits, scroll position and JavaScript state do not survive that switch. The spike has no persistence, vault, downloads, split views or extension management.
- [Worker](src/worker.rs) reuses the browser's [loader](../../crates/browser/src/loader.rs) and [IPC session](../../crates/browser/src/ipc.rs) by path. Cargo runs the existing filter build script. This keeps the prototype separate without publishing a new browser library or copying the engine. The relative paths require this checkout layout.
- Each navigation starts the same executable in renderer mode. The child lays out and rasterizes through the [Rust engine](../../crates/engine/src/lib.rs). The parent reads page metadata and a complete RGBA buffer over a pipe. The worker sends a bounded reply and signals Rune's waker. The window polls the reply, replaces the contents of a persistent Rune Pixels object and draws that image inside the page area. There is no shared GPU texture with the child. Scrolling still requires a new raster and frame transfer.
- Pointer coordinates map to the displayed viewport and document scroll offset. The engine's hit regions determine the action. Wheel events update the requested viewport. Scroll requests coalesce while a frame is pending. Typed text uses a Rune editor over the engine's single-field search rectangle. Same-origin GET submission goes back through the loader. The current engine API has no raw DOM keyboard or composition event channel. This does not implement general web text editing.
- Timing output goes to stderr. The frame measurement ends when the UI receives a renderer reply. The drawn measurement ends at Rune's frame callback. Neither measures physical monitor scanout.

## Dependency boundary

Rune is pinned to [b8b3310e](https://github.com/anomalyco/rune/tree/b8b3310e5a6bb34c7ba100d9fa42be6b59be086c). Its [dependency instructions](https://github.com/anomalyco/rune/blob/b8b3310e5a6bb34c7ba100d9fa42be6b59be086c/crates/rune/README.md#depending-on-rune) require no downstream `[patch.crates-io]` entries. The spike deliberately enables only the runtime, text, SVG, rendering and desktop backend features it uses. It does not use Rune's web view. The renderer dependency stays at its original path.

The lockfile resolved without a fork or a patch. `cargo tree --locked -d` does show duplicate raster and font libraries, including tiny-skia 0.11 and 0.12, png 0.17 and 0.18, read-fonts 0.37 and 0.47, and skrifa 0.40 and 0.50. The browser's extension loader also requires an explicit sha2 dependency, even though the prototype has no extension UI. Keeping a separate workspace avoids changing the main lockfile. A combined egui and Rune build was outside this test.

## Migration cost

| Area | Work needed for a switch |
| --- | --- |
| Page display | Replace the [egui texture and input handling](../../crates/browser/src/ui.rs) including zoom, selection, link previews, context menus and [form overlays](../../crates/browser/src/form.rs). Preserve the existing IPC boundary. |
| Tabs and windows | Port drag and drop, detach, [split panes](../../crates/browser/src/ui/split.rs), per-pane focus, resize handles, multi-window and private sessions, restoring tabs and confirming unsaved edits. |
| Browser controls | Rebuild address suggestions, menus, home, bookmarks and history, settings, reader and page color controls, the inspector and keyboard navigation. |
| Dialogs and panels | Port permissions, RAM budget prompts, downloads, print, passwords and extension review. The underlying storage and policy code can remain Rust. |
| Tests | Replace egui event simulation and geometry checks with Rune equivalents. Keep engine tests and page fixtures. |

**Recommendation** — Keep egui for now. The [current browser](../../crates/browser/src/tab.rs) and this prototype use the same page renderer. Rune can display its output, but a toolkit change leaves the HTML, CSS, JavaScript and form limitations in place. A migration would first need comparable split-pane, keyboard and input support, plus a like-for-like performance comparison.
