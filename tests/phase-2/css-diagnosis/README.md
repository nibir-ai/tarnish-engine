# CSS diagnosis · 28 December 2026

## Priorities by visible impact

| Rank | Work | Direct evidence and affected sites | Size and confidence |
| --- | --- | --- | --- |
| 1 | Intrinsic grid widths, starting with max-content | GitHub homepage activity cards collapse to a few letters per line. The repository, Mozilla and BBC also use unsupported grid features, but their layout failures have not been isolated to this cause. | Large. High for the ticker. |
| 2 | Group opacity and SVG descendant styles | GitHub homepage paints a hidden introduction, sign-up form and six black particle squares. Opacity would hide the group. Visible SVG paths also need page CSS for their colors. | Large. High for both mechanisms. |
| 3 | Sticky and fixed placement during scrolling | BBC loses its header and navigation. Docs.rs loses its toolbar. These are sticky in Chromium. Fixed positioning fails independently in the local probe. | Large. High for sticky navigation. No attribution to a particular fixed overlay on the live pages. |
| 4 | Focus selectors and empty clipping rectangles | GitHub home and repository expose “Skip to content”. The repository link overlaps the breadcrumb. Wikipedia's Rust page has a visible jump link and also reports rejected clips, but the link's selector has not been isolated. | Medium. High for GitHub. |
| 5 | Placeholder styling and form focus states | GitHub home draws a label and placeholder together. The outer introduction is hidden in Chromium without scripts. The standalone field isolates the collision. | Medium to large. High for the unfocused field. |

## Logged-out GitHub homepage

![Tarnished and Chromium with scripts off](homepage/side-by-side.png)

[Full Tarnished frame](homepage/tarnished.png) · [Full Chromium frame](homepage/chromium-off.png) · [Timing](homepage/timing.json). Captured at 930 × 914, 1× scale, no site workarounds, no web scripts. The Chromium reference is intentionally sparse. No content was revealed for this capture.

- **Ticker.** Chromium places the track at y = 1,414, below the initial frame. Its grid is 5,055px wide inside a clipped 930px viewport. Changing only its width to auto shrank it to 930px and changed the first card from 289 × 103 to 137 × 836. Restoring max-content reversed that change. Switching column auto-flow to row while the width was auto did not change those dimensions. [Tarnished's layout](../../../crates/engine/src/layout.rs) approximates max-content for one text child and clamps it to the parent. The grid misses that path. The cards inherit or specify anywhere wrapping, so the shaper breaks text to fit the compressed columns. The report also records unsupported column auto-flow and subgrid. In the [ticker reduction](pages/ticker.html), changing the track to a fixed 1,450px in a diagnostic copy restored readable words. [Ticker comparison](comparisons/ticker.png) · [Width control](comparisons/max-content.png) · [Wrapping control](comparisons/wrap.png). Ordinary wrapping, nowrap and anywhere matched in these examples.
- **Email.** The label sits absolutely over the empty input. The page sets placeholder opacity to zero, then reveals it on focus and moves the label with a transform. Chromium reported placeholder opacity zero. Tarnished's [input text path](../../../crates/engine/src/layout.rs) paints the placeholder as ordinary text. It has no separate placeholder style. Removing only the placeholder removes the collision. [Reduction](pages/email.html) · [Comparison](comparisons/email.png).
- **Skip link.** Both GitHub pages use a focus-dependent rule. The selector test fails even with a simple display declaration. The selector parser has no focus state. Independently, [the clip handler](../../../crates/engine/src/css.rs) recognizes an all-zero rectangle but misses an equally empty rectangle at 1px. Chromium computed a 1 × 1px clipped link. On the repository, keyboard focus restored an unclipped box. Preserve that accessibility behavior. [Four controls](pages/skip-link.html) · [Comparison](comparisons/skip-link.png).
- **Squares.** The homepage contains six 10 × 10 paths inside a 209 × 144 particle SVG. The parent has zero opacity. Chromium also computed zero opacity for the first paused particle and a purple fill. Tarnished ignores opacity and [passes root styles to the SVG rasterizer](../../../crates/engine/src/sprite.rs) without the page's path rules. The test shows black for CSS fill and purple for the equivalent SVG attribute. [Particles](pages/particles.html) · [Comparison](comparisons/particles.png) · [Opacity](pages/opacity.html) · [Comparison](comparisons/opacity.png). Correct opacity alone would hide the introduction until page scripts reveal it.

## Other isolated tests

All local comparisons use the same 400 × 222 viewport. The left image is Tarnished, the right Chromium 159 with scripts disabled.

| Probe | Result |
| --- | --- |
| [@supports](pages/supports.html) · [comparison](comparisons/supports.png) | Tarnished skips both blocks even though it supports grid. Only the positive condition should apply. |
| [@layer](pages/layer.html) · [comparison](comparisons/layer.png) | Layers are flattened. Source order wins in both tests. Chromium respects declared order for normal rules and reverses it for important rules. |
| [Fixed](pages/fixed.html) · [initial](comparisons/fixed.png) · [scrolled](comparisons/fixed-scroll.png) | The marker starts at y = 64 and scrolls away in Tarnished. Chromium pins it at y = 8 throughout. |
| [Sticky](pages/sticky.html) · [initial](comparisons/sticky.png) · [scrolled](comparisons/sticky-scroll.png) | Both start at y = 64. At scroll 144 only Chromium retains the marker at y = 8. Live crops show [BBC at 600px](comparisons/bbc-live.png) and [docs.rs at 277px](comparisons/docs-live.png). |
| [Contents](pages/contents.html) · [comparison](comparisons/contents.png) | The orange wrapper still paints and its children stack. Chromium makes all three children peers in the flex row. |

## Repeating the checks

From the repository root, run the following after a locked build.

```sh
target/debug/tarnish https://github.com/ --no-site-workarounds --size 930x914 --css-report
target/debug/tarnish tests/phase-2/css-diagnosis/pages/sticky.html --size 400x222 --scroll 144 --no-site-workarounds --dump --css-report --screenshot target/sticky.png
```

The [per-page reports](reports/) cover the [twelve audit URLs](../../capture-live.py) at 1100 × 790 and the homepage at 930 × 914. The repository uses github.com.json. Each run disabled workarounds and scripts. All loads completed. BBC had twelve failed resources and YouTube had one.

The flag prints JSON alone or adds ignored_css to --dump. At-rule counts cover parser encounters, with layers marked partial. Declarations count author matches during the final layout, including inline styles, repeated matches and overwritten declarations. Unmatched selectors, unsupported pseudo-elements and declarations inside skipped blocks may never reach those counters. Value reporting covers explicitly detected rejections and some partial implementations. Resolution failures are separate. The counters are bounded, omit raw URLs and quoted values, and do not measure visible impact. For example, Hacker News reported 59 rejected word-break values without an isolated visible failure.

All 13 replayed final frames matched the approved renderer pixel for pixel with diagnostics enabled. The ten existing fixture pairs were unchanged. Both workspace suites passed 134 tests, plus the optional grid reference. Formatting and Clippy passed.
