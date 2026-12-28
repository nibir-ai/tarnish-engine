# Item 2 · Inline layout

## A · Box edges and wrapping

Tarnished used to discard the box geometry when it flattened inline spans into text. Next to an inline-block it treated each uninterrupted stretch of text as one flex item. The [inline layout code](../../../crates/engine/src/layout/inline.rs) now reserves horizontal edges before breaking shaped text, paints the resulting fragments from the outermost box inward, and derives hit regions from the same coordinates. The [CSS default slice behavior](https://www.w3.org/TR/css-break-3/#break-decoration) leaves the cut edges open. Vertical padding and borders paint around the font without increasing the line height.

The existing flex row for atomic boxes now uses the spaces between words as wrap opportunities. Its text fragments are joined on the same line for Find and selection. The extra word nodes are bounded to 6,000 per document. Once that budget is exhausted, further mixed rows use the original paragraph grouping. The [tests](../../../crates/engine/tests/inline.rs) cover edge spacing, whitespace collapsing across nested and empty spans, nested backgrounds, line breaks, reflow after resizing, and positive and negative link hits.

| Fixture | Observed change after A |
| --- | --- |
| [02 before](../../audit/tarnished/02-default-styles.png) · [after](02-default-styles.png) | The space before the inline code sample uses the surrounding proportional font. This moves the code and period slightly left. Only a 47 × 12 region changed. |
| [04 before](../../audit/tarnished/04-inline-layout.png) · [after A](04-inline-layout.png) | The span reserves 24 px for padding and borders, moving the last word onto the second line. Words following the inline-block now use the rest of its line. Both paragraphs wrap at the same words as Chromium. The third paragraph moves down one line. |
| [07 before](../../audit/tarnished/07-links.png) · [after](07-links.png) | The space before the first link belongs to its parent. Its underline and clickable area now start at the first letter, x ≈ 51 instead of x ≈ 45. Only 6 × 2 pixels around the underline changed. |
| [09 before](../../audit/tarnished/09-forms.png) · [after](09-forms.png) | Collapsed spaces now separate labels, controls and adjacent buttons. Each restored gap contributes about 5 px. The controls themselves still need the planned forms work. |

The remaining six Tarnished PNGs and all ten Chromium PNGs matched the pre-change captures byte for byte. All ten local pages ran with site workarounds disabled. The default and all-features suites each passed 119 tests. The optional grid reference, formatting and Clippy with warnings denied also passed.

## B · Baselines

![Fixture 04 before, after both changes and in Chromium](comparison.png)

[Before](../../audit/tarnished/04-inline-layout.png) · [After A](04-inline-layout.png) · [After B](after.png) · [Chromium](../../audit/chromium/04-inline-layout.png). The strip shows the same crop from each 960 × 720 screenshot at original scale.

The [HTML rendering defaults](https://html.spec.whatwg.org/multipage/rendering.html#phrasing-content) now move subscript and superscript text via CSS. Author styles can override them. [CSS 2.2 vertical alignment](https://www.w3.org/TR/CSS22/visudet.html#propdef-vertical-align) leaves the offset to the browser. Tarnished raises superscripts by one third of the parent's font size plus 1 CSS pixel and lowers subscripts by one fifth plus 1 pixel. Nested offsets add up. The line accommodates both extremes and reserves the parent's normal line space even for a lone script. The tests check glyph positions, inherited line heights, links and background paint.

Only 04 changed from A. Its last line grew from 32 to 44.7 CSS pixels, within 0.1 px of Chromium's 44.66 px. The wrapping matches in this fixture. The blue inline-block is still a few pixels wider, its following text starts farther right and there are small vertical and rasterization differences. A first pass also resized controls in 09. Limiting the new line box calculation to shifted lines restored the exact A screenshot.

This work covers horizontal text. Empty inline boxes without glyphs still lack painted edges. Mixed bidirectional text, decorations across atomic children and exact alignment across fallback fonts need further testing. For line spacing the parent's minimum box uses the first run's font proportions, which can differ from the parent font.

Both the default and all-features suites passed 123 tests each after B. The optional grid reference passed separately, as did formatting and Clippy with warnings denied. The fixture dumps confirm that workarounds were disabled in every run. Only local fixture 10 ran scripts in Tarnished. All ten Chromium images matched the baseline. To repeat the local comparison, run `tests/capture-pages.sh target/inline-check`.

## Live recheck

The before column uses the prior checkpoint. Fresh captures used [the same capture script](../../capture-live.py) at 1100 × 790 with site workarounds and web scripts off in Tarnished, paired with Chromium 159 with JavaScript off. The timing files record each run, including the extra JS-on control. All three Tarnished loads reported complete with zero failures. Live content can change between runs. Hacker News rankings, timestamps and votes changed in this interval.

| Site | Before | After | Reference |
| --- | --- | --- | --- |
| [Wikipedia article timing](en.wikipedia.org/timing.json) | [Before](../sites/en.wikipedia.org/tarnished.png) | [After](en.wikipedia.org/tarnished.png) | [Chromium](en.wikipedia.org/chromium-off.png) |
| [Wikipedia portal timing](www.wikipedia.org/timing.json) | [Before](../sites/www.wikipedia.org/tarnished.png) | [After](www.wikipedia.org/tarnished.png) | [Chromium](www.wikipedia.org/chromium-off.png) |
| [Hacker News timing](news.ycombinator.com/timing.json) | [Before](../sites/news.ycombinator.com/tarnished.png) | [After](news.ycombinator.com/tarnished.png) | [Chromium](news.ycombinator.com/chromium-off.png) |

- **Wikipedia article.** In the Rust infobox, references 1 and 2 now sit above the baseline. The value column moves 8 px left and the slash after the release number and edit icon fits on the same line. The article title still starts at y = 111. The contents list above it is missing, the header shows blank controls, and “History” and “edit” still touch. The main paragraphs start in the same places as before.
- **Wikipedia portal.** The English selector text moves 16 px left, leaving space where Chromium shows a dropdown arrow. There is a small visual regression. The input and blue button now have a roughly 4 px gap where Chromium joins them, likely due to whitespace around atomic elements. The label still clips and the icon, selector arrow and language columns are still missing.
- **Hacker News.** The site name and “new” now have a visible 5 px gap. The title still begins at x = 276, far to the right of the logo. The first two stories still start 36 px apart, with 21 visible titles to Chromium's 22. The vote triangles are missing. The spacing change does not resolve the wider table layout.

## Planned follow-ups

- After item 2, diagnose why GitHub's navigation menu is visible, then report before making any fix.
- Keep both the missing inline SVG fill and the soft scaled SVG edges in item 3.
- Later, add web font support, including icon fonts.
