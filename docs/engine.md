# Engineering notes

## Where the code lives

| Responsibility | Source |
| --- | --- |
| Desktop UI, chrome and inspector | [ui.rs](../crates/browser/src/ui.rs), [icons.rs](../crates/browser/src/icons.rs), [horizon.rs](../crates/browser/src/horizon.rs) |
| Tab history, worker lifetime, frame scheduling | [tab.rs](../crates/browser/src/tab.rs) |
| Address parsing, redirects and resource policy | [loader.rs](../crates/browser/src/loader.rs) |
| Network and cosmetic rules | [blocker.rs](../crates/browser/src/blocker.rs), [build.rs](../crates/browser/build.rs), [filter sources](../assets/filters/README.md) |
| Persistent settings and encrypted credentials | [profile.rs](../crates/browser/src/profile.rs), [vault.rs](../crates/browser/src/vault.rs), [password UI](../crates/browser/src/ui/passwords.rs) |
| Transfers and library panels | [downloads.rs](../crates/browser/src/downloads.rs), [library.rs](../crates/browser/src/ui/library.rs) |
| Text search and forms | [reading.rs](../crates/browser/src/reading.rs), [form.rs](../crates/browser/src/form.rs), [forms.rs](../crates/engine/src/forms.rs) |
| Child process, Linux restrictions and wire format | [ipc.rs](../crates/browser/src/ipc.rs) |
| Embedding API and page state | [lib.rs](../crates/engine/src/lib.rs) |
| Element identity, text replacement and events | [dom.rs](../crates/engine/src/dom.rs), [script.rs](../crates/engine/src/script.rs) |
| Cascade, computed properties and defaults | [css.rs](../crates/engine/src/css.rs), [ua.css](../crates/engine/src/ua.css) |
| Inline formatting, sizing, display list and hit testing | [layout.rs](../crates/engine/src/layout.rs) |
| Glyphs, shapes and image decoding | [paint.rs](../crates/engine/src/paint.rs) |

## One navigation

1. The native shell starts a worker for the selected document. The browser owns the HTTP clients, cookies, cache, file access and compiled filters. It checks each redirect before following it. A navigation has a cancellation flag, byte and request allowances and an independent network report.
2. The worker launches Tarnish in renderer mode. It sends the URL, script permission and decoded document over pipes. The renderer parses with html5ever and scraper. Its first reply includes asset candidates and bounded sets of class names and IDs. The parent checks asset URLs, starts allowed transfers and computes cosmetic selectors while those requests run.
3. The loader accepts up to eight concurrent transfers per page. The first frame has a 38 ms coalescing window for cached or nearby assets. If all resources are ready sooner, rendering can start immediately. The worker collects later updates in windows of up to 70 ms. It permits interaction between draws and coalesces resize and scroll commands. Two outstanding responses are allowed per tab.
4. The renderer processes available sheets in document order and indexes selectors by a component of the rightmost compound. Full selector matching still determines specificity and eligibility. The cascade applies inherited text properties, custom properties with bounded substitution, width media conditions, presentational hints and inline declarations. Simple initial CSS imports and matched URL backgrounds can request additional fetches after the initial batch. Up to four additional waves share the original count and byte budgets. They stop when a script realm is active.
5. Consecutive text spans share a shaped paragraph. Inline boxes and replaced elements participate in wrapping rows with inherited alignment. This approximates inline placement and lacks full baseline alignment. Taffy resolves block, flex and grid geometry with callbacks into cosmic-text and replaced-element sizing. Tarnish emits a display list, link and control regions, semantic information and bounded line data for find and selection. Tiny-skia and the glyph cache paint the visible viewport. Image decoding and SVG rasterization occur in the child. Scroll reuses layout and rerasterizes visible runs.
6. The browser receives length-prefixed metadata and RGBA pixels. An egui texture holds the current frame. A replacement navigation drops the prior receiver and prevents late messages from replacing the new document. Idle renderer processes wait for the next command. A watchdog reaps a stuck or discarded child.
7. The built-in tour and explicitly permitted local files use a Boa realm. Opted-in network scripts run once after the initial fetch batch in an isolated renderer. The DOM bridge includes text replacement, element lookup, attribute edits, markup insertion, child movement, click handlers and a basic ready event. A render snapshot preserves wrapper identity across updates. This is a small subset of browser DOM and event-loop semantics.

The new tab is a native surface drawn in Rust. The [tour](../crates/browser/src/tour.html) is a local HTML fixture with its own inline script. Reader View uses a separate text-oriented stylesheet and a main-content heuristic. It can omit useful content and can expose text normally hidden by site styles.

## Tests and future work

The [pipeline suite](../crates/engine/tests/pipeline.rs) covers rendering and script behavior. The [browser suite](../crates/browser/tests/browser.rs) runs the production child and local HTTP fixtures. [Reference tests](../crates/engine/tests/reftests.rs) compare pixels at 800 × 600. Run the optional test with a trusted self-contained fixture and one relative match reference.

```sh
TARNISH_REFTEST="$PWD/crates/engine/tests/ref/grid.html" cargo test --locked -p tarnish-engine --test reftests -- --ignored
```

This covers a small subset of the Web Platform Tests reference format. There is no measured upstream pass rate. Priority work includes baseline alignment and line breaking, table sizing, clipping and positioning, cross-platform isolation, a full event model, media support, authenticated form workflows, a platform accessibility bridge and fuzzing. Script and vault boundaries need dedicated external review before broader use. See [verification](verification.md) and [security](../SECURITY.md).
