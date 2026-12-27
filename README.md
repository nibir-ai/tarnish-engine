<p align="center">
  <a href="docs/artwork.md"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/vigil-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/vigil-light.svg">
    <img src="docs/art/vigil-dark.svg" alt="Tarnish Engine — an independent browser and rendering engine written in Rust. An armored sentinel watches an eclipse above a ruined citadel." width="100%">
  </picture></a>
</p>

<p align="center">
  <a href="docs/guide.md"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/book-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/book-light.svg">
    <img src="docs/art/book-dark.svg" alt="Browser guide" width="32%">
  </picture></a>
  <a href="docs/engine.md"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/orbit-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/orbit-light.svg">
    <img src="docs/art/orbit-dark.svg" alt="Engine architecture" width="32%">
  </picture></a>
  <a href="SECURITY.md"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/key-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/key-light.svg">
    <img src="docs/art/key-dark.svg" alt="Security and privacy" width="32%">
  </picture></a>
</p>

**Tarnish** is a desktop browser with its own rendering engine. Open a document in the window or render it from the terminal. Both paths use the same parser, CSS cascade, layout tree, JavaScript bindings and rasterizer.

**Pre-alpha.** Start with static pages and local fixtures. Web scripts are off by default. JavaScript applications, sign-in flows and some search results still fail. Use test credentials only.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/forge-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/forge-light.svg">
    <img src="docs/art/forge-dark.svg" alt="I. Build from source — a hammer strikes a blade on an anvil." width="100%">
  </picture>
</p>

Use a current stable Rust toolchain. On Linux the desktop shell needs system fonts, OpenGL and a Wayland or X11 session.

```sh
git clone https://github.com/nibir-ai/tarnish-engine.git
cd tarnish-engine
cargo build --release --locked
./target/release/tarnish about:tarnish
```

Press **F12** on the built-in page, then click **Run a click event**. The handler changes the document, the renderer computes a new layout and the inspector shows the event in the console.

To install the executable and Linux desktop launcher for your user, run `cargo run --locked --example install-local`.

<p align="center">
  <a href="docs/engine.md#one-navigation"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/nave-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/nave-light.svg">
    <img src="docs/art/nave-dark.svg" alt="II. Inside the engine — a vaulted gallery leads to a rotating rose window." width="100%">
  </picture></a>
</p>

The browser owns the network connection. It checks each resource request and sends permitted bytes to the renderer over a pipe. The renderer returns pixels and a map of the elements you can interact with.

<p align="center">
  <a href="crates/browser"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/browser-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/browser-light.svg">
    <img src="docs/art/browser-dark.svg" alt="Browser source in crates/browser" width="49%">
  </picture></a>
  <a href="crates/engine"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/engine-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/engine-light.svg">
    <img src="docs/art/engine-dark.svg" alt="Renderer source in crates/engine" width="49%">
  </picture></a>
</p>

- [`tarnish`](crates/browser) runs the native shell, filters requests and manages profiles, downloads and the encrypted vault.
- [`tarnish-engine`](crates/engine) parses HTML with html5ever, resolves styles, computes layout with Taffy, shapes text with cosmic-text and paints with tiny-skia. Boa runs a limited JavaScript and DOM environment.

[Trace a navigation through the source](docs/engine.md#one-navigation) · [New tab](docs/new-tab.png) · [Download manager](docs/downloads.png)

<p align="center">
  <a href="docs/guide.md#headless-tools"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/raven-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/raven-light.svg">
    <img src="docs/art/raven-dark.svg" alt="III. Render a page from the terminal — a raven on a branch." width="100%">
  </picture></a>
</p>

```sh
./target/release/tarnish about:tarnish \
  --size 1200x820 --screenshot tour.png --dump > page.json

./target/release/tarnish https://example.com/ --network --screenshot example.png
```

The JSON dump includes text runs, hit regions, elements, supported forms and console output. Network timings go to stderr. The [browser guide](docs/guide.md) covers local scripts, private windows, keyboard navigation and the request log.

<p align="center">
  <a href="docs/verification.md"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/balance-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/balance-light.svg">
    <img src="docs/art/balance-dark.svg" alt="IV. Run the tests — a suspended pair of brass scales." width="100%">
  </picture></a>
</p>

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
```

For rendering changes, include a minimal HTML fixture and an assertion on geometry, pixels or interaction. Use a loopback server for network tests. The [verification notes](docs/verification.md) describe the pixel comparisons and controlled load test.

<p align="center">
  <a href="crates/browser/examples/engrave"><picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/art/wyrms-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="docs/art/wyrms-light.svg">
    <img src="docs/art/wyrms-dark.svg" alt="Two horned dragons breathe sparks toward the Tarnish seal. Open the engraving source." width="100%">
  </picture></a>
</p>

<p align="center">
  <a href="LICENSE">MPL-2.0</a> &nbsp; · &nbsp;
  <a href="assets/filters/README.md">Filter licenses</a> &nbsp; · &nbsp;
  <a href="assets/type/OFL.txt">Typeface</a> &nbsp; · &nbsp;
  <a href="docs/artwork.md">The engravings</a>
</p>
