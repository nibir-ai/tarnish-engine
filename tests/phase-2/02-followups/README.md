# Inline layout follow-ups

## Portal search gap

The newline separating two inline blocks collapses to a space. Item 2 started measuring that space. Tarnished ignored the inherited negative spacing set by the enclosing fieldset. On the [live portal](https://www.wikipedia.org/) at 1100 × 790 with scripts disabled, changing only the fieldset's computed word spacing in Chromium gave the following distances between the two boxes.

| CSS value | Gap |
| --- | ---: |
| Original −4px | 0px |
| normal | 3.9375px |
| Restored −4px | 0px |
| +4px | 7.9375px |

The [small reproduction](word-spacing.html) uses a different font size and two colored boxes. It keeps the newline and tests normal, negative and positive spacing. At 360 × 240, the old renderer gave three 4px gaps. Both the updated renderer and Chromium give 4, 0 and 10px.

![Colored blocks before and after the fix and in Chromium](word-spacing.png)

The change applies [CSS Text §7.1](https://www.w3.org/TR/css-text-3/#word-spacing-property) to remaining word separators before line breaking. The style inherits as a computed length. Normal resets it. Space advances have a zero minimum. The [tests](../../../crates/engine/tests/inline.rs) cover text, nonbreaking spaces, inherited lengths, resets, wrapping, multiple whitespace characters and adjacent boxes without whitespace. Mixed rows still use the parent font for the natural space width.

The three portal crops below show the previous checkpoint, the new live run and the previous Chromium reference, top to bottom. The boxes now touch. The clipped label and missing icons remain.

![Search bar before, after and Chromium](portal.png)

Both default and all-features workspace suites passed 125 tests each, plus the separate grid reference. Formatting and Clippy passed. All ten Tarnished fixtures with workarounds off and all ten Chromium references matched item 2 byte for byte.
