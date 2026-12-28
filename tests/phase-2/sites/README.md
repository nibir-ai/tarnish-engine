# Phase 2 · Live pages without site workarounds

[Open the twelve three-way comparisons](index.html) · [Timing and script checks](timing.json) · [Capture script](../../capture-live.py)

![GitHub and Mozilla in all three modes](preview.jpg)

**Keep inline layout as item 2.** GitHub and the BBC have larger visible failures, but they span several mechanisms. Neither screenshot isolates a single cause. [Fixture 04](../../pages/04-inline-layout.html) isolates lost inline padding and borders, wrong line breaks and missing subscript and superscript positioning. The joined headings on Wikipedia and the spacing on Hacker News give us places to check the results on real pages. Fixing inline layout alone is unlikely to recover GitHub's header or YouTube's grid.

**Item 3 should include two separate SVG checks.** Trace the missing CSS-colored inline rectangle in [fixture 06](../../pages/06-images.html) and investigate the [soft edges of the enlarged external SVG](../01/comparison.png). The latter is a separate sampling issue. Tarnished [rasterizes at the source dimensions](../../../crates/engine/src/paint.rs#L11), then [scales the bitmap with bilinear filtering](../../../crates/engine/src/paint.rs#L287). This is a likely explanation for softness, pending an isolated test. The corrected cover geometry should remain unchanged.

## Site findings

Each linked name jumps to the corresponding three screenshots. The cause column records hypotheses, including where different responses may confound the comparison.

| Site | Visible differences with scripts off | Likely cause or next check · hypothesis |
| --- | --- | --- |
| [crates.io](index.html#crates.io) | Both show only the JavaScript notice on green. Tarnished aligns it left, Chromium centers it. | The notice itself is expected with scripts off. Check text alignment on the fallback markup and its containing block. |
| [Docs.rs](index.html#docs.rs) | The cube and document icons are absent. The central search prompt has no visible blue field outline. Release rows still line up. | Check icon fonts or generated content and the focus styling of the search control. Both inputs exist in the dump. Release times change with the live feed. |
| [Wikipedia · Rust article](index.html#en.wikipedia.org) | Chromium shows a contents list above the title. Tarnished starts the article much higher, shows a skip link and empty controls, and joins History to edit. | The dump includes the contents navigation. Check visibility, clipping and positioning rules for the nonscripted header. Inline spacing may separately explain the joined edit link. |
| [Example Domain](index.html#example.com) | Both show the same centered English paragraph on gray with the same line breaks. Only small glyph differences are visible. | No material layout defect isolated. Font selection and rasterization could explain the small differences. |
| [GitHub · rust-lang/rust](index.html#github.com) | A tall dark Navigation Menu pushes the file list below the viewport. Chromium fits the navigation in a thin bar and shows filenames. Both have placeholder cells. | Check responsive visibility rules, visually hidden labels and menu positioning first. The loader received 21 stylesheets. Placeholder commit details also occur in Chromium without scripts. |
| [Hacker News](index.html#news.ycombinator.com) | The header links start much farther right. Vote triangles are faint or missing, and Tarnished fits roughly one fewer story. | Check table cell widths, inline whitespace, small background images and line height. The story order matches. |
| [BBC](index.html#www.bbc.com) | The tall advertising space and BBC masthead are missing. The headline starts higher, and the related story falls below the photograph instead of beside it. | Check reserved heights, logo paint and grid sizing. The log records 128 successful image requests and 12 image policy decisions. It does not identify a blocked logo as the cause. |
| [Google](index.html#www.google.com) | Tarnished shows a rectangular input and an Advanced search link. Chromium shows a rounded box with icons, different navigation and a footer at the bottom. | Different navigation text suggests a server or user-agent variant. Compare the returned HTML before attributing the change to form styling or page-height layout. |
| [Mozilla](index.html#www.mozilla.org) | The green hero flag and stepped lower edge disappear. The heading breaks after a different word. | Check inline SVG paint and decorative CSS separately. The dump includes SVG elements. Font metrics and hero width may explain the heading wrap. |
| [Rust](index.html#www.rust-lang.org) | The broad columns match. Tarnished uses a thin sans-serif title where Chromium shows a heavy slab serif. The yellow button uses mixed case and the language selector lacks an arrow. | The engine maps font families to generic faces. Check web fonts, text transformation and native select paint. Both Chromium load events came after the trigger. |
| [Wikipedia · portal](index.html#www.wikipedia.org) | The globe and language spokes survive. The search button clips its label, the selector arrow is missing and the language lists flow as dense bullet rows. | Check control sizing, icon or background paint and CSS multi-column lists. The paired portal test confirms that the width override was removed for this run. |
| [YouTube](index.html#www.youtube.com) | Both show loading placeholders. Tarnished stacks narrow rows with no thumbnail blocks. Chromium has a three-column thumbnail grid and circular avatars. | Check responsive track sizing, aspect ratios and percentage radii. One stylesheet failed in Tarnished, so missing CSS may contribute. The script-enabled capture predates its load event. |

## How to read the evidence

The gallery shows Tarnished without workarounds or scripts, Chromium without JavaScript, then Chromium with JavaScript. The observations compare **only the first two**. Each proposed cause is a hypothesis unless explicitly verified. A difference in markup, fonts, region, response time or server treatment of the user agent can also change a page. The three requests used each browser's normal user agent. We did not force identical HTML or accept consent prompts.

On 28 December 2026, the runner navigated all three views of each URL together at 1100 × 790 CSS pixels and 1× scale. It ran one site at a time. The three launch calls were at most 1 ms apart per site. The [Tarnished CLI](../../../crates/browser/src/main.rs) settles the page, then writes its dump and encodes that same frame. On the first byte of the dump the runner requested both Chromium screenshots together. Chromium completed the pair 49–333 ms after the trigger. These timestamps measure software requests and completion. They cannot guarantee simultaneous screen refresh.

All three views received successful document responses for all twelve URLs. The runner checked the renderer flags for each Tarnished page and tested script execution in each fresh Chromium context with a title-changing script. Google and YouTube in the third column and Rust in both Chromium columns were still waiting for the load event at the trigger. Chromium can wait for fonts during a screenshot. The separate [settled YouTube image](www.youtube.com/settled-on.png) is from an [earlier run](www.youtube.com/settled-timing.json) with a one-second wait after all three loads. It is excluded from the synchronized group.

## Switch checks

Run `cargo run --locked -- --no-site-workarounds https://www.wikipedia.org/` for the desktop session. Omit the flag to restore the default. The [six paired tests](../../../crates/engine/tests/site_workarounds.rs) render identical synthetic responses under the same URL in both modes. The [browser test](../../../crates/browser/tests/browser.rs) checks the flag across the process boundary and checks the next default launch.

| Workaround | Default | Switch enabled |
| --- | --- | --- |
| GitHub repository | Marketing panel and compact cell hidden, expanded cell shown | Author's original visibility |
| Wikipedia portal | Search icon revealed, button minimum width 100 px | Hidden icon, author's narrow button |
| Google Doodles | Artwork revealed, one slide and native click handler | Hidden artwork, both slides and no native click handler |
| YouTube | Generated basic view and search field | Original document and title |
| DuckDuckGo HTML form | POST search bar bound to a GET action | No synthetic search or submit actions |
| DuckDuckGo results | Destination URL used for the link | Original redirect URL preserved |

All 112 workspace tests passed in the default and all-features runs. The separate grid reference, formatting and Clippy with warnings denied passed. The [fixture runner](../../capture-pages.sh) set the switch for all ten pages. All twenty PNGs matched the item 1 baseline byte for byte. Only local fixture 10 ran scripts.

## Reproduce

From the repository root with Chromium on the path, run the following. The capture uses a temporary Python environment and the system Chromium sandbox. Set `CHROMIUM` to select another installed executable.

```sh
uv run --no-project --with playwright==1.66.1 python tests/capture-live.py
```

The runner saves untouched viewport PNGs, timing, dump and network data under a new `target/live-*` directory. Open its `index.html` to review the fresh images. Live content and timings will vary. Only screenshots and selected timing fields belong in this report. Keep raw page and network logs local.
