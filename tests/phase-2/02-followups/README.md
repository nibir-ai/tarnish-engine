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

## Word budget diagnostic

**No live page exhausted the budget.** The [76 layout passes](word-counts.csv) cover all twelve [audit URLs](../../capture-live.py), each with workarounds off and on. Measurements were taken on 28 December 2026 at 1100 × 790 with web scripts off. A temporary counter recorded the amount spent after visiting the document and counted every failed subtraction. All 24 navigations completed. The BBC had 12 image policy failures in both runs and YouTube had one failed stylesheet with workarounds off. These measurements describe the responses and viewport tested.

| Page | Peak off | Peak on | Final in both |
| --- | ---: | ---: | ---: |
| Wikipedia Rust article | 1,019 | 1,019 | 1,019 |
| GitHub Rust repository | 65 | 63 | 7 |
| Mozilla | 16 | 16 | 16 |
| BBC | 13 | 13 | 13 |
| docs.rs | 2 | 2 | 2 |
| crates.io, example.com, Hacker News, Google, Rust homepage, Wikipedia portal, YouTube | 0 | 0 | 0 |

[Each layout starts with 6,000](../../../crates/engine/src/layout.rs#L1174). [Flow::text_node](../../../crates/engine/src/layout.rs#L256) charges one per surviving ASCII space in eligible mixed text. Ordinary paragraphs, preformatted and nowrap runs do not spend it. The count approximates extra flex items. When a run exceeds the remaining allowance, the whole run falls back to a single paragraph. Smaller subsequent runs can still use the balance.

### Reproduction

[Generate the long page](word-budget.py) from the repository root. The compact version clips only the filler section so both probes fit on screen. Both versions still perform layout on the filler.

```sh
python3 tests/phase-2/02-followups/word-budget.py > target/long.html
python3 tests/phase-2/02-followups/word-budget.py --compact > target/compact.html
target/debug/tarnish target/long.html --size 740x280 --no-site-workarounds --dump
target/debug/tarnish target/compact.html --size 740x280 --no-site-workarounds --screenshot target/compact.png
```

![Repeated linked text before and after budget exhaustion](word-budget.png)

- The full page produced 608 recorded lines. The first link put three words beside the blue box. The repeated link at the end requested four additional spaces after all 6,000 had been spent. Its whole text started at y = 13,146, one line below its box at y = 13,122. The footer remained visible in the dump. The compact version had a matching link target at the new text position. Chromium kept both links wrapped the same way.
- Removing four spaces and their associated filler words let both probes fit exactly at 6,000 with zero refusals. Separately, a single 6,001-space run was refused in full. Both four-space probes still worked, spending eight in total.
- A proper fix would let the paragraph line breaker measure atomic boxes alongside shaped text, then emit per-line fragments for painting, selection and hit testing. That removes the need for one flex item per word. It needs bounded allocation and resize, baseline, copy, link and long-document tests. Raising the cap alone moves the failure point.

## GitHub header diagnostic

**The document runs out of CSS rule slots.** At desktop width the header should show a single navigation row. Its accessible heading should be visually clipped and its mobile toggle hidden. [Cascade::extend_media](../../../crates/engine/src/css.rs#L586) admits 16,384 parsed rules in total, including 37 built-in rules in this build. Later rules silently disappear. The 6,000-space budget operates independently.

The live [Rust repository](https://github.com/rust-lang/rust) trace with workarounds and scripts off showed 12,476 stored rules before the 838,890-byte Primer brand stylesheet. The next two sheets started at 16,384. The [header stylesheet](https://github.githubassets.com/assets/7207.110f44a664d3f8cb.module.css) arrived with HTTP 200 and 18,728 bytes. None of it entered the cascade. It contains the heading's `clip-path: inset(50%)` rule, the mobile toggle's desktop `display: none` and the list's desktop `display: flex` inside `@media (width >= 1012px)`. The label and controls have separate rules.

The [small control page](header.html) has three base rules and three late rules. The [generator](header-budget.py) inserts unrelated rules before the final style block. Run from the repository root with no argument for the failure or pass a count from the table.

```sh
python3 tests/phase-2/02-followups/header-budget.py > target/header-limit.html
target/debug/tarnish target/header-limit.html --size 1100x340 --no-site-workarounds --screenshot target/header-limit.png
```

| Extra rules | Stored before final sheet | Tarnished result | Content top |
| ---: | ---: | --- | ---: |
| 0 | 40 | Heading clipped, toggle hidden, horizontal navigation | 80px |
| 16,341 | 16,381 | All three rules still apply | 80px |
| 16,342 | 16,382 | Navigation stacks vertically | 128px |
| 16,343 | 16,383 | Mobile toggle also appears | 152px |
| 16,344 | 16,384 | Heading also appears | 228px |

![Header control, failure and Chromium](header-budget.png)

All five Chromium screenshots were byte-identical. Repeating the five Tarnished captures and the compact word probe after removing temporary counters yielded identical pixels to the instrumented build. No rule limit or layout fallback was changed. This isolates the missing styles. Additional header differences may remain after those rules are admitted.
