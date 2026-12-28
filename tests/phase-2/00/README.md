# Item 0 · Original page colors

The [profile default](../../../crates/browser/src/profile.rs#L97) forced dark recoloring even though [the renderer](../../../crates/engine/src/theme.rs#L7) defaults to the site's original colors. The profile now starts in Original. Saved theme values still take precedence. The toolbar switches between Dark and Light, and Settings → Page colors also offers Original. No toolbar layout or browser theme changed.

## Desktop evidence

[Fixture 08](../../pages/08-flexbox.html) in the same 1440 × 960 isolated Wayland environment with separate data directories. The comparison shows the same crop of each desktop screenshot, before on the left and after on the right.

![Dark and original page colors in a fresh profile](comparison.png)

[Before](before.png) · [After](after.png) · [Existing profile with Dark saved](saved-dark.png)

The saved Dark window matched the before capture in a 1240 × 800 region starting at (184, 68). The new tests check fresh persistent and private profiles, reopening each saved theme and clicking the existing toolbar control.

## Verification

- After formatting, 101 workspace tests and the separate local grid reference passed.
- After the default change, 102 workspace tests and the separate grid reference passed. The all-features run also passed. Formatting and Clippy with warnings denied passed.
- After each change, [the capture script](../../capture-pages.sh) rendered all ten pages in both engines. Each output matched its [Phase 1 PNG](../../audit/index.html) byte for byte. The CLI already used original colors. The desktop screenshots demonstrate the change.
- The browser was built and tested from the checkout. No installation or migration was performed.

## Site-specific behavior observed in this baseline

These rules are still active where their conditions match. The disable switch and live Chromium comparisons are pending. None of the ten local fixtures uses one of these hosts.

| Site | Special behavior | Source |
| --- | --- | --- |
| GitHub repositories | Hide marketing and compact cells, force expanded filename cells and override table, row and cell geometry | [Detection](../../../crates/engine/src/lib.rs#L429) and [CSS](../../../crates/engine/src/github.css) |
| Wikipedia portal | Override search button size, icon display and input minimum width on the home page | [Style injection](../../../crates/engine/src/lib.rs#L438) |
| Google Doodles | With scripts off, reveal the homepage artwork, adjust navigation and card layout, select a single visible slide and handle carousel buttons natively | [Detection](../../../crates/engine/src/lib.rs#L180), [CSS](../../../crates/engine/src/doodles.css), [slide selection](../../../crates/engine/src/lib.rs#L458) and [buttons](../../../crates/engine/src/lib.rs#L605) |
| YouTube | With scripts off, substitute a basic listing, search or watch details view using embedded data and constructed thumbnail URLs | [Entry point](../../../crates/engine/src/lib.rs#L185), [extraction](../../../crates/engine/src/youtube.rs) and [CSS](../../../crates/engine/src/youtube.css) |
| DuckDuckGo HTML search | Bind the specific POST search bar to a GET search | [Form collection](../../../crates/engine/src/forms.rs#L18) |
| DuckDuckGo HTML results | Unwrap result links via the uddg query parameter for link display, copying and navigation | [Link resolution](../../../crates/engine/src/dom.rs#L56) |

This inventory covers browser and engine code that special-cases a website's content or navigation. User-selected search providers, filter lists, extension matches and site permissions serve separate purposes.
