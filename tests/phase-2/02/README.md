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

## Planned follow-ups

- After item 2, diagnose why GitHub's navigation menu is visible, then report before making any fix.
- Keep both the missing inline SVG fill and the soft scaled SVG edges in item 3.
- Later, add web font support, including icon fonts.
