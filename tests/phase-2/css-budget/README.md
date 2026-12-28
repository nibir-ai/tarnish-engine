# CSS rule limits · 28 December 2026

GitHub used **17,000 rules**. The old document limit excluded the last 616, including the stylesheet that hides the mobile toggle and lays out the desktop navigation. No other page in this sample exceeded either old limit.

![GitHub repository in Tarnished before and after the change, alongside Chromium](github.png)

[Before](github-before.png) · [After](github-after.png) · [Chromium with JavaScript off](github-chromium.png)

At 1100 × 790, the desktop navigation now occupies one row. The “Navigation Menu” label and mobile toggle are gone. The first directory name moved from y = 796 to y = 419. A separate live check confirmed the change with scripts and workarounds off. The skip link still obscures the breadcrumb area, some controls crowd each other, and the icons and colors differ from Chromium. Only GitHub changed among the twelve matched final frames.

## Measurements

Each pair shows before → after. RSS is the median peak resident memory of a renderer process, in MiB. Replay and live times are in milliseconds. [Raw measurements](measurements.csv) include all 120 timed replays, plus one live observation repeated on each version's five rows.

| Host | Rules | Largest block | CSS bytes | Peak RSS | Replay | Live load |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| crates.io | 291 | 46 | 82,462 | 18.19 → 18.12 | 27.4 → 27.9 | 1057 → 1053 |
| docs.rs | 2,733 | 29 | 159,166 | 23.89 → 24.04 | 60.6 → 62.2 | 267 → 546 |
| en.wikipedia.org | 1,234 | 229 | 247,846 | 126.12 → 126.18 | 1095.4 → 1100.1 | 2646 → 2637 |
| example.com | 39 | 2 | 2,271 | 17.28 → 17.15 | 21.0 → 21.1 | 217 → 238 |
| github.com | 17,000 | 4,269 | 2,622,054 | 69.67 → 69.71 | 302.3 → 310.8 | 715 → 747 |
| news.ycombinator.com | 134 | 35 | 9,559 | 26.32 → 26.28 | 71.3 → 69.2 | 1491 → 1456 |
| www.bbc.com | 960 | 3 | 99,211 | 139.36 → 139.35 | 957.9 → 973.3 | 1412 → 1890 |
| www.google.com | 243 | 3 | 20,076 | 21.96 → 22.08 | 38.7 → 38.8 | 480 → 516 |
| www.mozilla.org | 894 | 9 | 134,771 | 67.12 → 67.27 | 180.7 → 176.5 | 529 → 575 |
| www.rust-lang.org | 2,278 | 425 | 108,718 | 32.33 → 32.28 | 89.2 → 88.0 | 813 → 801 |
| www.wikipedia.org | 376 | 6 | 61,654 | 49.31 → 49.38 | 101.6 → 104.6 | 1049 → 1023 |
| www.youtube.com | 199 | 5 | 36,308 | 21.08 → 21.00 | 24.3 → 24.0 | 848 → 772 |

- **Inputs.** Used the [twelve audit URLs](../../capture-live.py) on Linux with site workarounds and web scripts off. A temporary capture recorded the parent’s length-prefixed renderer messages, preserving the HTML, ordered asset batches and frame requests. The same byte stream went to both renderers. Raw web responses and temporary instrumentation are excluded from the commit.
- **Counts.** A separate counting build allowed up to 65,536 rules at both levels. No sample reached that ceiling. The totals describe the final cascade, including the 37 built-in rules, embedded stylesheets and loaded external sheets. Bytes count decoded CSS passed to the parser, including the 2,103-byte built-in sheet. Rules count parsed style rules, excluding unsupported syntax, individual style attributes and grouping wrappers. The block count includes descendants. This measures the engine's workload.
- **Controlled timing.** Compared locked release builds from `0ccb768` and the updated tree. For each capture, ran one warm-up per version and five timed pairs in alternating order. Each fresh `--renderer` process read its saved stream on stdin and wrote frames to a null sink. Wall time includes process startup, parsing, layout and painting every requested frame. Peak RSS is Linux `wait4` maximum resident set size, including fonts, page data and images. The browser parent and network are excluded. The sum of site medians rose from 2,970.56 to 2,996.35 ms (+0.87%). Per-site changes in median peak RSS ranged from −128 to +148 KiB. Small changes are within the range of run-to-run variation.
- **Network timing.** Separate release runs used `--size 1100x790 --no-site-workarounds --dump --network` and a screenshot, with up to three independent navigations at once. Live load is the reported elapsed time. All navigations completed. The BBC recorded 11 and 12 resource failures respectively, and YouTube one in each run. Live results include network and content changes. Use replay to compare renderer cost.

## Protection and warnings

[Limits and tests](../../../crates/engine/src/css/budget.rs) · [Cascade parser](../../../crates/engine/src/css.rs)

| Limit | Sample maximum | New ceiling |
| --- | ---: | ---: |
| Rules per document | 17,000 | 32,768 |
| Rules per nested block | 4,269 | 16,384 |
| CSS input per cascade rebuild | 2,622,054 bytes | 6 MiB |
| Selectors | 19,836 | 65,536 |
| Declarations | 38,497 | 98,304 |

The ceilings allow roughly two to four times the largest observed workload. An independent 128 KiB guard bounds an individual selector list before tree construction. The existing depth limit of eight and media group limit of 16 remain. These limits constrain stylesheet processing, not total process memory. The loader retains its separate per-resource restrictions.

Nested groups share their ancestors' remaining rule allowance. A full block can leave room for following siblings. An excessive selector or declaration count stops the current rule list without installing a partial rule. A sheet that exceeds the remaining byte allowance is skipped whole. Each limit reports drops in the page console and the `console` field of `--dump`. Warnings count occurrences per reason for the current cascade to bound log size. They do not count every rule inside a skipped block. None of the matched pages produced budget warnings.

## Verification

The [original header reproduction](../02-followups/header-budget.py) now gives byte-identical screenshots at 0, 16,341, 16,342, 16,343 and 16,344 filler rules. Page content starts at y = 80 in all five. At 32,728 filler rules, the last three rules no longer fit and the console reports the document limit. The automated cases also exercise nested overflow, exact fits, warning aggregation and reset, oversized sheets and selector lists.

The default and all-features suites passed 132 tests each. The optional grid reference passed separately. Formatting and Clippy with warnings denied passed. All ten Tarnished fixture captures and all ten Chromium references were byte-identical to the prior checkpoint.

The next diagnostic checkpoint covers `@supports`, layer precedence, fixed and sticky positioning, `display: contents`, and reporting unsupported CSS on the twelve pages. The mixed-inline word budget remains unchanged.
