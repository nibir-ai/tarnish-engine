[![Tarnish Engine — a copper armillary sphere turning around a sword above a mountain horizon](docs/armillary.gif)](docs/artwork.md)

<p align="center">
  <a href="#build">Build</a> &nbsp; · &nbsp;
  <a href="docs/guide.md">Browser guide</a> &nbsp; · &nbsp;
  <a href="docs/engine.md">Architecture</a> &nbsp; · &nbsp;
  <a href="docs/verification.md">Tests</a> &nbsp; · &nbsp;
  <a href="SECURITY.md">Security</a>
</p>

**Tarnish** is a desktop browser and an independent rendering engine written in Rust. The window and the headless CLI share the same parser, CSS cascade, layout tree, JavaScript bindings and rasterizer. You can follow a request from the network to the pixels on screen in two crates.

> **Pre-alpha.** Static pages and local fixtures are the best place to start. Web scripts are off by default. Modern JavaScript apps, sign-in flows and some search results still fail. Use test credentials only.

## Build

Use a current stable Rust toolchain. The desktop build needs system fonts, OpenGL and a Wayland or X11 session on Linux.

```sh
git clone https://github.com/nibir-ai/tarnish-engine.git
cd tarnish-engine
cargo build --release --locked
./target/release/tarnish about:tarnish
```

The built-in page has a live DOM example. Open the inspector with **F12**, click **Run a click event** and watch the text and console update. To install the Linux launcher and executable for the current user, run `cargo run --locked --example install-local`.

## Render a page from the terminal

```sh
./target/release/tarnish about:tarnish \
  --size 1200x820 --screenshot tour.png --dump > page.json

./target/release/tarnish https://example.com/ --network --screenshot example.png
```

The JSON dump contains text runs, hit regions, elements, supported forms and console output. Network timings go to stderr. The [browser guide](docs/guide.md) covers local scripts, private windows, keyboard navigation and the request log.

## Inside the engine

| Crate | Responsibility |
| --- | --- |
| [`tarnish`](crates/browser) | Native shell, navigation, HTTP, content filtering, process supervision, history, encrypted vault and downloads |
| [`tarnish-engine`](crates/engine) | Document tree, selectors, computed styles, layout, text shaping, display lists, hit testing and a limited DOM bridge |

The browser passes document bytes to a renderer process. It checks each resource request and sends permitted assets back as they arrive. The renderer builds the page with html5ever, Taffy and cosmic-text, then paints the viewport with tiny-skia. Boa runs the supported JavaScript subset. [Trace one navigation →](docs/engine.md#one-navigation)

<details>
<summary>Desktop screenshots</summary>

| New tab | Built-in page and downloads |
| --- | --- |
| ![A bronze sunset over the new-tab search field](docs/new-tab.png) | ![The download manager beside a local document](docs/downloads.png) |

</details>

## Development

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
```

Rendering fixes should include a minimal HTML fixture and an assertion on geometry, pixels or interaction. For network changes, use a loopback server. [Verification notes](docs/verification.md) describe the pixel comparisons and the controlled load test.

## License

The source is licensed under [MPL-2.0](LICENSE). The [filter lists](assets/filters/README.md) and [Grenze Gotisch typeface](assets/type/OFL.txt) carry their own licenses.
