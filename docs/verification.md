# Verification

## Local build

Tarnish 0.2.1 was checked on x86-64 Linux using Rust 1.101.0, Wayland and Niri. The desktop entry passed `desktop-file-validate`. The installed executable matched the release build byte for byte.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
TARNISH_REFTEST="$PWD/crates/engine/tests/ref/grid.html" \
  cargo test --locked -p tarnish-engine --test reftests -- --ignored
```

The default suite passed 49 tests. The optional local reference comparison also passed. The reference harness accepts a trusted, self-contained HTML file with a relative `<link rel="match">`. It compares the two RGBA images at 800 × 600.

| Tests | Coverage |
| --- | --- |
| [Engine pipeline](../crates/engine/tests/pipeline.rs) | CSS, image padding, background offsets and repeats, scroll and zoom, control layout, scripts and static fallbacks |
| [Reference comparisons](../crates/engine/tests/reftests.rs) | Flex, grid, cascade and sizing |
| [Browser process](../crates/browser/tests/browser.rs) | IPC, redirects, origin checks, filtering, late stylesheets and interaction |
| [Native UI](../crates/browser/src/ui.rs) | Tab actions and typed queries at 125% zoom, including named submit buttons and Enter |
| [Vault](../crates/browser/src/vault.rs) and [transfers](../crates/browser/src/downloads.rs) | Synthetic logins, encrypted file round trips, damaged files, passphrase changes, checksum mismatch, filenames, pause and cancellation |

## Controlled load test

```sh
cargo build --release --locked
cargo run --locked --example load-lab -- target/release/tarnish
```

The [loopback server](../crates/browser/examples/load-lab.rs) serves a document, 32 images delayed by 65 ms each and a stylesheet delayed by 600 ms. The harness checks that the style reaches the final layout and all 34 requests succeed. It starts five new processes at 1024 × 700 and records the medians.

| First frame received | Process wall time | Requests |
| ---: | ---: | ---: |
| 60 ms | 618 ms | 34 |

The first frame can precede styling. Wall time includes startup and a JSON dump. Neither measurement establishes interactive latency on a public website.

## Live compatibility checks

The release binary rendered the Google homepage at widths of 440, 760 and 1200 CSS pixels. The field stayed inside the viewport and both buttons had distinct hit targets. The Google results response contained a JavaScript interstitial. Tarnish offered its same-origin fallback link. DuckDuckGo's HTML endpoint returned searchable text and result links in a separate test.

These observations depend on the response, locale, network and session. Live pages are excluded from CI. The layout and form regressions use synthetic documents with no captured site data.
