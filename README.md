# Tarnished

Tarnished is a desktop web browser written in Rust. Keep a reference open beside your work in [split view](docs/split-view.png), switch to Reader View for long pages, and pick up where you left off from the new tab.

[![Tarnished with vertical tabs and a focused sidebar address field beside the new tab landscape](docs/new-tab.png)](docs/new-tab.png)

## Install on Linux

Build with stable Rust. You’ll need system fonts, OpenGL and a Wayland or X11 session.

```sh
git clone https://github.com/nibir-ai/tarnish-engine.git
cd tarnish-engine
cargo build --release --locked
cargo run --locked --example install-local
```

Open **Tarnished** from Applications. To run without installing, skip the last command and use `./target/release/tarnish`. The command and profile directory retain the original `tarnish` name.

**Pre-alpha.** Use trusted pages and test credentials only. Web scripts are off by default. Some search results, web apps and sign-in flows fail. Keep sensitive accounts in another browser. See [Security and privacy](SECURITY.md).

## Browse

| To | Use |
| --- | --- |
| Collapse or expand the sidebar | Ctrl+B |
| Search or open an address | Ctrl+L, then type. Use the arrow keys to pick a local match. |
| Open a new tab or restore a closed one | Ctrl+T or Ctrl+Shift+T |
| Save a page or open bookmarks | Ctrl+D or Ctrl+Shift+B |
| Put two tabs side by side | Ctrl+Alt+H |
| Return to a single page | Ctrl+Alt+U |
| Read without page styling | F9 |
| Save a PDF | Ctrl+P |

The [browser guide](docs/guide.md) covers downloads, page colors, memory limits, private windows and extensions. The name comes from the Tarnished in *Elden Ring*. See the [artwork notes](docs/artwork.md) for the original landscape and typeface.

## Developer tools

Press **F12** on any page to inspect its elements and console. For an offline example, press **F12** on a new tab, select **Open sample page**, then **Add paragraph**. **Latest** jumps to the new element.

[View the full-size inspector screenshot](docs/inspector.png)

### Render from the terminal

```sh
./target/release/tarnish about:tarnish \
  --size 1200x820 --screenshot sample.png --dump > page.json

./target/release/tarnish https://example.com/ \
  --network --screenshot example.png
```

The JSON dump includes text runs, hit regions, elements, supported forms and console output. Network timings go to stderr.

Use `--no-site-workarounds` with the desktop browser or a terminal capture to disable the [six site-specific rules](tests/phase-2/00/README.md#site-specific-behavior-observed-in-this-baseline) for that session. This leaves script permissions and content filtering unchanged. The rules are on by default. Check `site_workarounds` and `scripts_running` in `--dump` to verify the renderer settings. The [fixture runner](tests/capture-pages.sh) disables the rules.

### Architecture

[Engine architecture](docs/engine.md) traces a [navigation](docs/engine.md#one-navigation) from the first request to the rendered document. See also the [Chromium loading comparison](docs/research/chromium-loading.md).

The native sidebar and floating address field adapt [Zen Browser desktop UI code](assets/zen/README.md) to egui. The build reads the bundled style declarations offline.

The [browser](crates/browser) owns the network connection, checks each request and passes permitted bytes to the renderer over a pipe. It also manages profiles, downloads and the encrypted vault.

The [renderer](crates/engine) parses HTML with html5ever, resolves styles, computes layout with Taffy, shapes text with cosmic-text and paints with tiny-skia. Boa runs a limited JavaScript and DOM environment. The renderer returns pixels and a map of interactive elements.

## Tests

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
```

For rendering changes, include a minimal HTML fixture and an assertion on geometry, pixels or interaction. Use a loopback server for network tests. See [verification notes](docs/verification.md) for pixel comparisons and the controlled load test.

## License

[MPL-2.0](LICENSE) · [Zen UI attribution](assets/zen/README.md) · [Filter licenses](assets/filters/README.md) · [Typeface license](assets/type/OFL.txt)
