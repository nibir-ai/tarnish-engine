# Verification

## Local build

The Tarnished 0.3.0-dev release build was checked on x86-64 Linux using Rust 1.101.0 and isolated Wayland windows. The desktop entry passed `desktop-file-validate`. The installed executable matched the release build byte for byte.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
TARNISH_REFTEST="$PWD/crates/engine/tests/ref/grid.html" \
  cargo test --locked -p tarnish-engine --test reftests -- --ignored
```

The sidebar build passed 139 default tests on Linux. A headless Wayland session with an isolated profile was used to inspect the expanded and collapsed sidebar, split view, inspector, settings and downloads. The optional local reference comparison also passed. The reference harness accepts a trusted, self-contained HTML file with a relative `<link rel="match">`. It compares the two RGBA images at 800 × 600.

| Tests | Coverage |
| --- | --- |
| [Engine pipeline](../crates/engine/tests/pipeline.rs) | CSS, image padding, background offsets and repeats, scroll and zoom, inline baselines, line breaking, table spans, positioning, clipped paint and hit regions, control layout, event propagation, page themes, isolated extension globals and static fallbacks |
| [Reference comparisons](../crates/engine/tests/reftests.rs) | Flex, grid, cascade, sizing and clipped absolute insets |
| [Browser process](../crates/browser/tests/browser.rs) | IPC, redirects, origin checks, filtering, late stylesheets, extension CSS, interaction and multi-page PDF export with overwrite protection |
| [Native UI](../crates/browser/src/ui.rs) | Vertical tabs, sidebar collapse, narrow windows, floating address selection across split panes, split shortcuts, drag and resize, detaching, page colors and query submission at 125% zoom |
| [RAM checks](../crates/browser/src/ui/budget.rs) and [extension loader](../crates/browser/src/extensions.rs) | Process sampling, simulated budget refusals, both warning dialog choices, URL patterns, changed files and unsupported permissions |
| [Vault](../crates/browser/src/vault.rs) and [transfers](../crates/browser/src/downloads.rs) | Synthetic logins, encrypted file round trips, damaged files, passphrase changes, checksum mismatch, filenames, pause and cancellation |

## Controlled load test

```sh
cargo build --release --locked
cargo run --locked --example load-lab -- target/release/tarnish
```

The development binary passed all five runs. Timing figures below are from the earlier release build.

The [loopback server](../crates/browser/examples/load-lab.rs) serves a document, 32 images delayed by 65 ms each and a stylesheet delayed by 600 ms. The harness checks that the style reaches the final layout and all 34 requests succeed. It starts five new processes at 1024 × 700 and records the medians.

| First frame received | Process wall time | Requests |
| ---: | ---: | ---: |
| 60 ms | 618 ms | 34 |

The first frame can precede styling. Wall time includes startup and a JSON dump. Neither measurement establishes interactive latency on a public website.

## Document loading investigation

The [REA comparison](research/chromium-loading.md) exercises a timer, frame callback, module, promise and scripted click in Chromium and Tarnished. Engine tests separately supply a synthetic data response to a pending fetch and check that a different origin is rejected. Browser tests exercise the parent policy. A separate local HTTPS smoke test used a temporary copy of the development build with a loopback certificate trusted only by its HTTP client. An inline module scheduled a timer on window load, fetched a JSON object and replaced the waiting message with a new heading. Both requests returned HTTP 200 and the renderer reported the expected text. No system trust settings changed. Live applications can require many additional APIs.

An earlier development build rendered documents from 11 public pages. The Rust homepage went from a wrapped navigation header to one row at 1200 CSS pixels after the root font size fix. Hacker News gained aligned story text and site link colors. GitHub still showed misplaced navigation and overlapping controls. A Wikipedia article placed the infobox above the main text. YouTube returned placeholders with scripting off. A completed HTTP request is insufficient to establish page compatibility.

A second local HTTPS check used a page that loaded an external module, a view module and a shared data module. With scripts disabled the browser made one request and left the placeholder untouched. With the explicit session grant the browser made four requests and rendered “Three modules loaded” before the load handler fired. The temporary test build trusted only the extra loopback certificate for this check. The installed build uses its standard trust configuration. Engine tests cover re-exports, duplicate dependencies, cycles, missing modules and disallowed URLs.

## 0.3.0-dev window checks

In isolated Wayland windows the Wikipedia article on Rust displayed the opening paragraphs beside its infobox. The portal search button had a readable label. GitHub’s Rust repository showed its file list above the fold, though some commit fields remained placeholders. Hacker News row numbers aligned near the stories. YouTube basic search returned public titles and thumbnails on multiple runs. One response left the original loading shell on screen during development. A separate regression covers offering search when that shell has no listing data. Video playback remains unsupported. A DuckDuckGo result originally led to a blank script redirect. The installed build exposed the Wikipedia article link directly and rendered its text. Reddit returned a JavaScript verification form and Google Search returned a script-dependent redirect.

## Live compatibility checks

The release binary rendered the Google homepage at widths of 440, 760 and 1200 CSS pixels. The field stayed inside the viewport and both buttons had distinct hit targets. The Google results response contained a JavaScript interstitial. Tarnished offered its same-origin fallback link. DuckDuckGo's HTML endpoint returned searchable text and result links in a separate test.

The Google Doodles homepage was checked with scripts off at 400, 928 and 1340 CSS pixels. At 928 pixels the collage had been blank, the category labels clipped and the featured artwork shifted down and right. The corrected layout showed the collage, three separate category links, centered artwork and SVG icons. Opening the menu exposed the library links and the next arrow switched the featured card. The pipeline suite checks translation and hit testing, sprite reuse and sizing, repeating dots, responsive menus and carousel navigation.

These observations depend on the response, locale, network and session. Live pages are excluded from CI. The layout and form regressions use synthetic documents with no captured site data.
