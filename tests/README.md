# Tarnished · Phase 1 rendering audit

28 December 2026 · Linux · commit `b610f23ae601f04421b5d4e2c9758b933f2937d5` · Tarnished 0.3.0-dev · Chromium 159.0.8154.112

**Usability verdict** — Tarnished can display and navigate simple static documents. It cannot yet be relied on for a general browsing session. A page can finish loading successfully and still lack its main content or working controls.

[Open all ten screenshot pairs](audit/index.html) · [Desktop launch](audit/desktop.png) · [Desktop forms](audit/desktop-forms.png) · [Twelve live pages](audit/live.jpg)

The audit uses the checked-in browser, including the grid and inline SVG experiments already in that commit. Those experiments are incomplete. Phase 1 added test assets, captures and this report. Engine and UI files match the commit.

## Build and run

| Check | Observed result |
| --- | --- |
| `cargo build --locked -j4` | Debug build succeeded |
| `cargo run --locked` | Opened the [Tarnished new tab](audit/desktop.png) in an isolated 1440 × 960 Wayland session with a fresh profile. The process was still running at capture and was then stopped. |
| Earlier E0308 in `tab.rs` | Did not reproduce. [Reply](../crates/browser/src/tab.rs#L18) uses an anyhow error and the [disconnected channel branch](../crates/browser/src/tab.rs#L361) now creates that error type. |
| `cargo test --workspace --locked -j4` | 101 passed, 0 failed. The 39 browser unit, 9 browser integration, 49 pipeline and 4 reference checks leave one optional reference ignored. |
| Optional local grid reference | Passed separately with the command below |
| `cargo clippy --locked --workspace --all-targets --all-features -j4 -- -D warnings` | Passed |
| `cargo fmt --all -- --check` | Failed in engine files `css.rs`, `css/grid.rs`, `layout.rs`, `lib.rs` and `sprite.rs`. Left untouched. |

The displayed product name is Tarnished. The Cargo target and executable are still named `tarnish`. The browser’s [fresh profile defaults to dark page colors](../crates/browser/src/profile.rs#L97). The [command-line viewport](../crates/engine/src/lib.rs#L111) defaults to original page colors. This explains the color difference between the desktop and the comparison captures. It does not explain the missing controls.

## What happens after navigation

[Tab work](../crates/browser/src/tab.rs#L35) starts a [session](../crates/browser/src/ipc.rs#L283) in the parent. A [renderer child](../crates/browser/src/ipc.rs#L148) receives the document, then assets and user input. The parent [pumps incoming resources](../crates/browser/src/ipc.rs#L412) and [requests frames](../crates/browser/src/ipc.rs#L545). Each frame contains pixels and page information used for links, forms and text. [The tab](../crates/browser/src/tab.rs#L354) uploads the pixels to a desktop texture. A completed request says nothing about whether the page's application started.

| Stage | Status | Evidence and boundary |
| --- | --- | --- |
| Networking | Partial | [Loader](../crates/browser/src/loader.rs#L367) fetches HTTP(S), checks redirects and handles cache and cookies. [Document decoding](../crates/browser/src/loader.rs#L567) handles files and selected types. [Subresources](../crates/browser/src/loader.rs#L671) run in bounded workers. There are [128 slots and 40 MiB](../crates/browser/src/loader.rs#L326) per navigation. Cross-origin resources, scripted requests and MIME types have policy checks. Arbitrary form POST and general Fetch are missing. |
| HTML parsing | Working for static HTML | [Document construction](../crates/engine/src/dom.rs#L17) passes a complete document to html5ever, indexes elements and resolves the base URL. It honors the scripting flag for fallback markup. [Fragment insertion](../crates/engine/src/dom.rs#L279) handles some later changes. Incremental network parsing with scripts executing mid-parse is missing. |
| CSS | Partial | [Default styles](../crates/engine/src/ua.css), [sheet loading](../crates/engine/src/lib.rs#L418), [selector matching and cascade](../crates/engine/src/css.rs#L640) and [property conversion](../crates/engine/src/css.rs#L989) work for a subset. Unsupported values can silently drop out. Image fitting, inline decorations, baseline shifts and form defaults diverged in the fixtures. |
| Layout | Partial | [Tree construction](../crates/engine/src/layout.rs#L322) combines cosmic-text measurements with [Taffy box layout](../crates/engine/src/layout.rs#L690). [Emission](../crates/engine/src/layout.rs#L773) produces clips, hit regions and drawing commands. Tested block sizes, margins and flex rows matched. Inline boxes and controls failed. |
| Paint | Partial | [Image decoding](../crates/engine/src/paint.rs#L11) and [rasterization](../crates/engine/src/paint.rs#L137) use resvg, tiny-skia and shaped glyphs. [Inline SVG handling](../crates/engine/src/sprite.rs#L106) did not produce the expected green rectangle. The tests do not establish support for complex compositing, video or animation. |
| JavaScript | Partial | [Boa bindings](../crates/engine/src/script.rs#L335), [script execution](../crates/engine/src/script.rs#L589), [module loading](../crates/engine/src/modules.rs#L118), [tasks](../crates/engine/src/script.rs#L678) and [clicks](../crates/engine/src/script.rs#L741) support simple DOM updates. Web scripts are off by default. [Origin, HTTPS and CSP checks](../crates/browser/src/loader.rs#L522) and [isolated execution](../crates/browser/src/ipc.rs#L95) restrict opt-in scripts. [Fetch](../crates/engine/src/fetch.js#L21) accepts a limited anonymous GET. Full browser APIs and embedded browsing contexts are missing. |

Some current results depend on [YouTube and Doodles handling](../crates/engine/src/lib.rs#L179), [special styles](../crates/engine/src/lib.rs#L429) or a [search-specific form binding](../crates/engine/src/forms.rs#L18). Those are poor indicators of general support. No domain-specific changes were made for this audit.

## Ten controlled comparisons

The same local file was rendered at **960 × 720 CSS pixels, device scale 1** in both engines. These are page images, excluding toolbars. The test machine has Liberation Sans installed. Native default styles and font rasterization vary. Findings are based on visible behavior and measured geometry, not a pixel similarity threshold. A second run produced byte-identical PNGs within each engine.

| Fixture | Tarnished | Chromium | Finding |
| --- | --- | --- | --- |
| [01 Text wrapping](pages/01-text-wrapping.html) | [PNG](audit/tarnished/01-text-wrapping.png) | [PNG](audit/chromium/01-text-wrapping.png) | Same word breaks, long token wrapping, explicit newline and spaces. Minor glyph differences. |
| [02 Default styles](pages/02-default-styles.html) | [PNG](audit/tarnished/02-default-styles.png) | [PNG](audit/chromium/02-default-styles.png) | Ordered list starts at 1 instead of 4. Nested bullets and vertical margins differ. |
| [03 Block layout](pages/03-block-layout.html) | [PNG](audit/tarnished/03-block-layout.png) | [PNG](audit/chromium/03-block-layout.png) | Centered 520 px column starts at x = 220. The 390 px and 260 px children align. |
| [04 Inline layout](pages/04-inline-layout.html) | [PNG](audit/tarnished/04-inline-layout.png) | [PNG](audit/chromium/04-inline-layout.png) | Missing span border and padding, wrong wraps around the inline box, and no subscript or superscript shift. |
| [05 Box model](pages/05-box-model.html) | [PNG](audit/tarnished/05-box-model.png) | [PNG](audit/chromium/05-box-model.png) | The two outer boxes match at 372 × 132 and 320 × 96 px. |
| [06 Images](pages/06-images.html) | [PNG](audit/tarnished/06-images.png) | [PNG](audit/chromium/06-images.png) | Natural and half sizes work. Cover stretches the circle into an oval. The 80 × 60 green SVG rectangle at (32, 512) is absent. |
| [07 Links](pages/07-links.html) | [PNG](audit/tarnished/07-links.png) | [PNG](audit/chromium/07-links.png) | Matching wrapping. The dump resolves the relative file, records link regions across both lines and maps the destination to y = 392. Actual scroll navigation was not exercised by this short fixture. |
| [08 Flexbox](pages/08-flexbox.html) | [PNG](audit/tarnished/08-flexbox.png) | [PNG](audit/chromium/08-flexbox.png) | Space distribution, unequal flex growth and the two wrapped rows matched here. |
| [09 Forms](pages/09-forms.html) | [PNG](audit/tarnished/09-forms.png) | [PNG](audit/chromium/09-forms.png) | Checkbox tick and select arrow missing. The three-row textarea is one line tall. Both buttons in the second form are inert. |
| [10 Basic JS](pages/10-basic-js.html) | [PNG](audit/tarnished/10-basic-js.png) | [PNG](audit/chromium/10-basic-js.png) | Both show green status text and Count 0. Tarnished draws a smaller button. [Two clicks](audit/after-clicks.png) produced Count 2. Without local permission, the initial text remained and there was no click target. |

**Forms cross-check.** File URLs have no search actions by policy. Serving the same page over [loopback HTTP](audit/http-forms.png) produced one search form with two distinct actions, Search and Submit. The second form had no targets. The [collector](../crates/engine/src/forms.rs#L74) and [browser editor](../crates/browser/src/form.rs#L15) implement a single editable search field. Checked values may become hidden parameters. That is insufficient for editing a normal form. No real user information was submitted.

## Ranked problems

Ordered by visible impact on browsing. Each item distinguishes a reproduced symptom from a likely investigation area.

1. **Whole applications are absent.** Crates.io displayed only its JavaScript notice. YouTube displayed a limited search view without playback. The default loading policy and missing browser APIs are separate constraints. These runs used the default policy and do not establish which scripts would succeed with permission. A complete modern web platform is a long-term engineering project. Enabling all scripts would not supply missing APIs.
2. **Images can vanish or change shape.** Mozilla's green flag was absent and fixture 06 isolates a missing CSS-colored SVG. The exact SVG failure still needs tracing. For cover, [the CSS conversion](../crates/engine/src/css.rs#L1170) only distinguishes contain and [the image box](../crates/engine/src/layout.rs#L924) otherwise scales each axis independently. This is a small, well-isolated first repair.
3. **Inline content changes line breaks.** Fixture 04 loses 24 px of horizontal border and padding. [Ordinary inline content](../crates/engine/src/layout.rs#L500) is merged into text spans and [returns before box construction](../crates/engine/src/layout.rs#L625). Text around an inline box can wrap as a group. The result pushes later paragraphs out of place.
4. **Forms look editable when they are not.** The checkbox, select, notes and second form on page 09 lack usable control behavior. Correct display, focus, editing, reset and submission are separate tasks.
5. **Large pages can be slow or incomplete.** The BBC sample recorded 128 successful image requests and 12 image policy decisions. Its first frame appeared at 2.34 s and network completion at 14.77 s. A policy decision can have multiple causes. This single debug run does not isolate download, layout or paint cost.
6. **Defaults change meaning and spacing.** [List markers](../crates/engine/src/layout.rs#L583) count previous elements and ignore the requested starting number. The [default stylesheet](../crates/engine/src/ua.css) lacks the nested list and baseline treatment seen in Chromium.

### Live checks

[Thumbnail sheet](audit/live.jpg), left to right by row. All 12 runs used the debug CLI at 1100 × 790 with web scripts off. All returned an image. Content depends on the response, region and date. These observations are separate from the controlled comparisons.

| Row | Left | Middle | Right |
| --- | --- | --- | --- |
| 1 | crates.io showed one notice and no actions | docs.rs showed a search box and releases | The English Wikipedia Rust article showed paragraphs and an infobox |
| 2 | example.com showed one paragraph | GitHub's rust-lang/rust file list had placeholder cells | Hacker News displayed the numbered list |
| 3 | BBC displayed a partial layout with large empty areas | Google displayed its search page | Mozilla's English homepage displayed text with the flag missing |
| 4 | Rust's homepage showed a header and columns | Wikipedia's portal showed the globe and language links | YouTube showed its basic search view |

## Reproduction

From the repository root, run the following on Linux with Cargo, Chromium and ImageMagick. The script uses a temporary Chromium profile and writes fresh images, layout dumps and logs under `target/page-audit/`. It leaves the checked-in captures untouched.

```sh
tests/capture-pages.sh
TARNISH_REFTEST="$PWD/crates/engine/tests/ref/grid.html" cargo test --locked -p tarnish-engine --test reftests -- --ignored
target/debug/tarnish tests/pages/10-basic-js.html --scripts --size 960x720 --click 61,95 --click 61,95 --dump
target/debug/tarnish https://www.mozilla.org/en-US/ --network --size 1100x790 --screenshot target/page-audit/mozilla.png
```

For the HTTP form check, run `python3 -m http.server 38371 --bind 127.0.0.1 --directory tests/pages` and use a second terminal to run `target/debug/tarnish http://127.0.0.1:38371/09-forms.html --size 960x720 --dump`. Stop the temporary server after inspection.

## Decision before Phase 2

Start with the cover sizing failure in fixture 06. Explain the cause against the CSS Images specification, implement one general correction, run all ten pairs again, inspect the output and commit that correction separately. Keep SVG paint, inline layout and controls as separate work. The browser design proposal remains deferred until the basic pages render correctly. This audit stops before implementation.
