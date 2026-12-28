# Item 1 · Centered object-fit cover

![The orange circle in Tarnished before and after the change, and in Chromium](comparison.png)

[Before](../../audit/tarnished/06-images.png) · [After](after.png) · [Chromium](../../audit/chromium/06-images.png) · [Fixture 06](../../pages/06-images.html)

The old style flag only distinguished `contain` from a stretched image. The [CSS parser](../../../crates/engine/src/css.rs#L1178) now distinguishes `fill`, `contain` and `cover`. For `cover`, [layout](../../../crates/engine/src/layout.rs#L939) picks the larger of the width and height scale factors. It centers the resulting image and limits its paint area to the intersection of the content box and the existing clip.

Following [CSS Images 3 sizing](https://www.w3.org/TR/css-images-3/#cover-contain) and [default positioning](https://www.w3.org/TR/css-images-3/#the-object-position), the 240 × 120 source scales to 300 × 150. The 240 × 150 content box crops 30 CSS pixels from each side. Chromium draws slightly sharper edges. Authored `object-position`, `object-fit: none` and `scale-down` remain unsupported. The separate inline SVG at the bottom of the fixture still lacks its green fill.

## Verification

- The new [wide and tall PNG tests](../../../crates/engine/tests/pipeline.rs#L316) failed before the fix and passed afterward. They check the center marker, image edges and padding. The checks for contain, default fill and explicit fill passed both times.
- 105 workspace tests passed in each of the default and all-features runs. The separate grid reference, formatting and Clippy with warnings denied also passed.
- [Captured](../../capture-pages.sh) all ten pages at 960 × 720 in Tarnished and Chromium 159 before and after. The before captures matched the audit files byte for byte. Only Tarnished fixture 06 changed. All RGBA pixels outside its cover box at (32, 320) were identical. The comparison uses equal, unscaled crops.
- The site-specific switch is a separate checkpoint. None of the local fixtures uses a special-cased host.
