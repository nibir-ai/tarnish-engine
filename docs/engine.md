# Engineering notes

See the [Chromium loading investigation](research/chromium-loading.md) for source references, the REA scenario and the measured document lifecycle.

## Where the code lives

| Responsibility | Source |
| --- | --- |
| Desktop UI, chrome and inspector | [ui.rs](../crates/browser/src/ui.rs), [icons.rs](../crates/browser/src/icons.rs), [panels](../crates/browser/src/ui/library.rs) |
| Native windows and split layout | [windows.rs](../crates/browser/src/ui/windows.rs), [split.rs](../crates/browser/src/ui/split.rs) |
| Process sampling and RAM checks | [memory.rs](../crates/browser/src/memory.rs), [budget.rs](../crates/browser/src/ui/budget.rs) |
| Unpacked extensions and local files | [extensions.rs](../crates/browser/src/extensions.rs), [local.rs](../crates/browser/src/ui/local.rs) |
| Print to PDF | [print.rs](../crates/browser/src/print.rs) |
| Tab history, worker lifetime, frame scheduling | [tab.rs](../crates/browser/src/tab.rs) |
| Address parsing, redirects and resource policy | [loader.rs](../crates/browser/src/loader.rs) |
| Network and cosmetic rules | [blocker.rs](../crates/browser/src/blocker.rs), [build.rs](../crates/browser/build.rs), [filter sources](../assets/filters/README.md) |
| Persistent settings and encrypted credentials | [profile.rs](../crates/browser/src/profile.rs), [vault.rs](../crates/browser/src/vault.rs), [password UI](../crates/browser/src/ui/passwords.rs) |
| Transfers and library panels | [downloads.rs](../crates/browser/src/downloads.rs), [library.rs](../crates/browser/src/ui/library.rs) |
| Text search and forms | [reading.rs](../crates/browser/src/reading.rs), [form.rs](../crates/browser/src/form.rs), [forms.rs](../crates/engine/src/forms.rs) |
| Child process, Linux restrictions and wire format | [ipc.rs](../crates/browser/src/ipc.rs) |
| Embedding API and page state | [lib.rs](../crates/engine/src/lib.rs) |
| Element identity, text replacement and events | [dom.rs](../crates/engine/src/dom.rs), [script.rs](../crates/engine/src/script.rs), [events.js](../crates/engine/src/events.js) |
| Cascade, computed properties and defaults | [css.rs](../crates/engine/src/css.rs), [ua.css](../crates/engine/src/ua.css), [theme.rs](../crates/engine/src/theme.rs) |
| Inline formatting, sizing, display list and hit testing | [layout.rs](../crates/engine/src/layout.rs), [table.rs](../crates/engine/src/layout/table.rs) |
| Glyphs, shapes and image decoding | [paint.rs](../crates/engine/src/paint.rs), [sprite.rs](../crates/engine/src/sprite.rs) |

## One navigation

1. The native shell starts a worker for the selected document. The browser owns the HTTP clients, cookies, cache, file access and compiled filters. It checks each redirect before following it. A navigation has a cancellation flag, byte and request allowances and an independent network report.
2. The worker launches Tarnished in renderer mode. It sends the URL, script permission and decoded document over pipes. The renderer parses with html5ever and scraper. Its first reply includes asset candidates and bounded sets of class names and IDs. The parent checks asset URLs, starts allowed transfers and computes cosmetic selectors while those requests run.
3. The loader accepts up to eight concurrent transfers per page. The first frame has a 38 ms coalescing window for cached or nearby assets. If all resources are ready sooner, rendering can start immediately. The worker collects later updates in windows of up to 70 ms. It permits interaction between draws and coalesces resize and scroll commands. Two outstanding responses are allowed per tab.
4. The renderer processes available sheets in document order and indexes selectors by a component of the rightmost compound. Full selector matching still determines specificity and eligibility. The cascade applies inherited text properties, custom properties with bounded substitution, width media conditions, presentational hints and inline declarations. Simple initial CSS imports and matched URL backgrounds can request additional fetches after the initial batch. Up to four additional waves share the original count and byte budgets. They stop when a script realm is active. Scripted data requests use a separate bounded queue.
5. Consecutive text spans share a shaped paragraph. Inline boxes and replaced elements participate in wrapping rows with inherited alignment. A second layout pass reserves space below the baseline when adjacent items have different descents. Taffy resolves block, flex and grid geometry with callbacks into cosmic-text and replaced-element sizing. Tarnished emits a display list, link and control regions, semantic information and bounded line data for find and selection. Tiny-skia and the glyph cache paint the visible viewport. Image decoding and SVG rasterization occur in the child. Scroll reuses layout and rerasterizes visible runs.
6. The browser receives length-prefixed metadata and RGBA pixels. An egui texture holds the current frame. A replacement navigation drops the prior receiver and prevents late messages from replacing the new document. Idle renderer processes wait for the next command. A watchdog reaps a stuck or discarded child.
7. The built-in tour and explicitly permitted local files use a Boa realm. Opted-in network scripts run once after the initial fetch batch in an isolated renderer. The DOM bridge includes element creation, lookup, live attributes, class lists, datasets, text replacement, markup insertion, node movement, click handlers and readiness events. Modules and deferred external scripts run after the document becomes interactive. [Module discovery](../crates/engine/src/modules.rs) reads static imports and re-exports from Boa's syntax tree. The parent applies its normal script policy to each dependency, with up to 16 additional requests over four rounds. URL resolution uses each importing module as the base. A per-document cache lets cyclic and shared imports refer to one module instance. No filesystem loader is installed. Timers, animation callbacks and data replies can invalidate the scene after the first frame. A render snapshot preserves wrapper identity across updates. This is a small subset of browser DOM and event-loop semantics.

The new tab is a native surface drawn in Rust. The [tour](../crates/browser/src/tour.html) is a local HTML fixture with its own inline script. Reader View uses a separate text-oriented stylesheet and a main-content heuristic. It can omit useful content and can expose text normally hidden by site styles.

## Windows and documents

Each window holds its own tabs and split trees. The application draws windows sequentially with one normal profile, loader and memory monitor. A split leaf refers to a tab. Moving or detaching it preserves the worker and navigation history. The RAM check samples the process tree, reserves space for pending work across windows and adds an estimate for the proposed operation. It cannot enforce a hard process quota.

The parent selects extension rules for the final URL and passes the matching source text into the renderer. Enabled content scripts have separate Boa globals and share a mutable document. Their bindings include [inline style edits](../crates/engine/src/style.js). Reader View uses its own stylesheet. Page colors adjust computed text, border and surface colors before painting. Theme changes invalidate the layout snapshot.

Print requests go to the current tab worker. It rasterizes the existing document in 720 × 1044 CSS pixel slices at double resolution. This path skips further network discovery. The browser writes an image-only PDF through a temporary file and refuses to overwrite an existing destination.

## What the renderer handles

* **Text and inline boxes.** Paragraphs support `overflow-wrap: anywhere`, `break-word`, `word-break: break-all` and `white-space: pre-line`. Consecutive line breaks reserve blank lines. Images and inline blocks align to text baselines by default. Top, middle and bottom alignment use the line box. A paragraph still uses one wrapping policy, and complex inline formatting remains approximate.
* **Floats and images.** Block layout handles left and right floats, clearance and flow roots. Each paragraph uses a single available width, so text may stay narrow until the next paragraph after a float. The renderer can request a matching `picture` source or `srcset` candidate after layout. It estimates width from the image width attribute or viewport and assumes 1× density. The HTML `sizes` algorithm is incomplete.
* **Tables.** Multirow tables use shared grid tracks with intrinsic sizing, pixel and percentage width hints, captions, row groups, `colspan` and `rowspan`. A zero row span extends to the end of its group. Single rows, unsupported structures and oversized tables fall back to independent wrapping rows. The grid path allows up to 64 columns and 512 rows and limits the number of placements. Border collapsing and the full CSS table sizing algorithm remain open.
* **Positioning and clipping.** Relative and absolute boxes accept offsets and the `inset` shorthand. Absolute offsets use the nearest positioned ancestor or the initial viewport. Sibling paint order accounts for `z-index`. Rectangular `overflow: hidden` and `clip` bounds apply to painting, hit regions and text selection through scrolling and zoom. Nested scrolling, rounded overflow clips, fixed and sticky positioning, and full stacking contexts remain open. Auto and scroll overflow stay visible so the page can still reach the content.
* **Responsive styles.** The cascade tracks the root font size for rem, checks stylesheet media attributes, preserves usable members of grouped selectors, and handles common grid minmax tracks, two-value gaps and flex shorthand. Length expressions support calc, min, max and clamp for absolute, font and viewport lengths. Mixed percentages that require a containing block are unresolved.
* **Events.** The renderer snapshots the path to the window before dispatching a scripted click. Listeners can capture, bubble, run once, be removed, stop propagation or cancel a summary toggle. Multiple ready handlers can coexist. Native link and form actions still go directly to the browser. General pointer, keyboard and input events are outside this subset.

## Site compatibility

Tarnished applies simple CSS translations to the painted box, its descendants, clipping, links and scroll anchors. The image renderer supports centered `object-fit: contain` and small repeating circular dot tiles with explicit dimensions. External SVG icons can reference a same-origin SVG or symbol by fragment through `href` or `xlink:href`. The loader fetches the sheet once and decodes the requested fragments within the page image budget.

With scripts off, the [Google Doodles homepage rules](../crates/engine/src/doodles.css) reveal the artwork and show all three category links together. Native buttons move through the featured cards. Google supplies the same search URL for all three category links in the HTML. The static presentation depends on the site's markup and does not run the animations or games.

Repository pages on GitHub and the Wikipedia portal have small scoped stylesheet adjustments. The HTML search endpoint on DuckDuckGo has a dedicated query binding. When page scripts are off, [the YouTube view](../crates/engine/src/youtube.rs) reads bounded JSON values from known assignments in the public HTML. It escapes displayed text, validates video IDs and constructs links and thumbnail paths on fixed hosts. Normal resource and navigation checks still apply. This view never evaluates the script source or accesses media streams. Changes to a site's response can break these adaptations.

## Tests and future work

The [pipeline suite](../crates/engine/tests/pipeline.rs) covers rendering and script behavior. The [browser suite](../crates/browser/tests/browser.rs) runs the production child and local HTTP fixtures. [Reference tests](../crates/engine/tests/reftests.rs) compare pixels at 800 × 600. Run the optional test with a trusted self-contained fixture and one relative match reference.

```sh
TARNISH_REFTEST="$PWD/crates/engine/tests/ref/grid.html" cargo test --locked -p tarnish-engine --test reftests -- --ignored
```

This covers a small subset of the Web Platform Tests reference format. There is no measured upstream pass rate. Alongside the rendering limitations above, priorities include cross-platform isolation, a full event model, media support, authenticated form workflows, a platform accessibility bridge and fuzzing. Script and vault boundaries need dedicated external review before broader use. See [verification](verification.md) and [security](../SECURITY.md).
