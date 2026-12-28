# Scrolling diagnosis · 28 December 2026

**Confirmed on two pages.** The UI moves the last bitmap immediately. It has exactly enough rows for the old viewport. Until the replacement arrives, the uncovered rows show the [panel background](../../../crates/browser/src/ui.rs#L1922), [#151614](../../../crates/browser/src/icons.rs#L6). The renderer can already have finished painting while the strip is still visible.

![Wheel bursts in the real Tarnished window](comparison.png)

[Full local capture](local.png) · [Full Doodles capture](doodles.png) · [Two ticks on Doodles](two.png) · [Input and screen trace](trace.csv)

## Reproduction

Open [the 6,400px local page](long.html) or https://doodles.google/ in a release build with a fresh private window. Wait for loading to finish, leave the pointer over the page and scroll down from rest. Test one wheel tick, a burst of four ticks 8ms apart, Down and Page Down. Inspect frames during motion. A screenshot taken after scrolling settles misses the strip.

I used the actual egui window on an isolated Linux X11 display with software graphics, 1240 × 850 window, 1240 × 756 page, 100% zoom, scale 1, original colors, scripts off and the default workarounds on. The initial reproduction used an uninstrumented build. I measured the solid background run from the bottom up at x = 636 with XGetImage and verified the heights in the saved full frames.

| Peak observed bottom strip | Local | Doodles |
| --- | ---: | ---: |
| One wheel tick | 16px | 37px |
| Four ticks | 47px | 152px |
| Down, traced | 48px | 48px |
| Page Down, traced | 658px | 658px |

Two ticks in the clean release build after removing the probes exposed 69px on Doodles. The traced four-tick run exposed 53px locally and 131px on Doodles. Peaks depend on frame timing. The observed 60px is plausible and is not a ceiling.

## One Down press on Doodles

Temporary timestamp probes in a separate release build logged UI, worker and renderer events on the same clock. No artificial delays were inserted. Zero is the UI reading the key. The input generator was invoked 3.90ms earlier, including process startup. Screen samples record read completion on the virtual display, with roughly 0.5–1ms sampling uncertainty. They include presentation to X11 but exclude physical display latency. These are individual observations, not typical hardware latencies.

| Stage | Elapsed from key read | Time in stage |
| --- | ---: | ---: |
| [Update requested offset and position old texture](../../../crates/browser/src/ui.rs#L1280) | 0.006ms | 0.006ms |
| [Queue view](../../../crates/browser/src/tab.rs#L436) | 0.013ms | 0.007ms |
| Worker picks up request | 0.019ms | 0.006ms |
| [Start sending draw](../../../crates/browser/src/ipc.rs#L517) | 0.026ms | 0.007ms |
| [Renderer enters render](../../../crates/browser/src/ipc.rs#L232) | 0.048ms | 0.022ms |
| [Reuse layout](../../../crates/engine/src/lib.rs#L719) | 0.055ms | 0.007ms |
| Allocate target and start paint | 0.565ms | 0.510ms |
| [Rasterize visible content](../../../crates/engine/src/paint.rs#L158) | 12.771ms | 12.206ms |
| Send metadata and start pixel write | 12.784ms | 0.013ms |
| Finish transferring 3,749,760 RGBA bytes | 14.918ms | 2.134ms |
| Worker has frame | 14.956ms | 0.038ms |
| [UI picks up reply](../../../crates/browser/src/tab.rs#L354) | 17.255ms | 2.299ms |
| Convert pixels | 17.954ms | 0.699ms |
| Stage texture update | 17.960ms | 0.006ms |
| First complete frame sampled | 22.121ms | 4.161ms |

The [draw rectangle](../../../crates/browser/src/ui.rs#L1305) moves vertically by (bitmap scroll − requested scroll) × zoom. At 0.006ms the request was 48 and the bitmap was at 0. At **2.857ms** the top color band had shortened from 64 to 16 rows and the bottom 48 rows were panel color. Painting was still in progress. At **22.121ms** the top band still measured 16 rows and the gap had disappeared. The page did not jump again as the image caught up. The gap lasted about 19.3ms. Locally it lasted about 9.5ms, from 3.146 to 12.659ms.

## Wheel movement and jumps

- On Doodles, one raw 80px tick moved from 48 to 128 in 52 smoothed increments of 0.08–6.01px. Only 11 render requests were sent because [one is allowed in flight](../../../crates/browser/src/tab.rs#L436). At 31.03ms the requested offset was 91.30 but the bitmap was at 53. The predicted 38px gap was sampled at 34.04ms. It finally cleared at 213.85ms. Locally, one tick took 37 increments and 23 requests. Early visible row transitions were about 4–7ms apart and slowed near the end.
- Four ticks moved 320px on both pages. The largest single UI movement was 36.01px locally and 23.85px on Doodles. Requested offsets were monotonic in each direction. The uneven increments include intentional wheel smoothing. Large changes in bitmap offset are compensated by the translation. I saw no independent backwards snap in these runs.
- Page Down deliberately moves 87% of the viewport in one step, here 657.72px. The scrollbar also updates the request [after the image is positioned](../../../crates/browser/src/ui.rs#L1323). A one-paint mismatch during dragging is possible, unverified.

In [trace.csv](trace.csv), IMAGE gives requested and painted offsets and the predicted gap. PIXELS gives the measured strip height and top color run. Unchanged samples are omitted. Arrow and wheel each start their own clock.

## Proposal for review

1. Keep requested and presented offsets separate. Never expose pixels outside the last valid bitmap. For a large jump, keep the old complete view until the new one is ready, then present it in one step. Synchronize hit testing, selection and scrollbar with the presented view. This can add one render round trip of perceived delay on a miss.
2. Paint up to 192 CSS pixels above and below the viewport. Keep the layout viewport unchanged. Crop from the larger bitmap and request a replacement when fewer than 128px remain in the travel direction. Coalesce pending targets. Accept a reply only if it still covers the presented view and belongs to the current document, layout and scale. Invalidate on content changes. Clamp at document ends and respect bitmap size and memory limits.
3. At 1×, a 1240 × 756 RGBA image grows from 3.58 to 5.39 MiB at full padding. Each full copy costs another **1,904,640 bytes (1.82 MiB)**. CPU and graphics copies can coexist. At 2× the extra bytes quadruple. A full transfer grows by 50.8%. Within coverage, movement can reuse the texture.

### Speed estimate

I replayed the two page loads through the renderer with a pipe reader, discarding three warmups and measuring 20 scrolls at 16px intervals per size. These are medians. A taller viewport approximates extra raster and transfer work. It can change layout, so this is a cost estimate only. It excludes UI conversion, texture upload and presentation.

| Page | Raster target | Render | Pipe read including transfer | Render through receipt |
| --- | --- | ---: | ---: | ---: |
| Local | 1240 × 756 | 0.67ms | 0.89ms | 1.57ms |
| Local | 1240 × 1140 | 1.07ms | 1.97ms | 3.06ms |
| Doodles | 1240 × 756 | 8.04ms | 0.87ms | 8.92ms |
| Doodles | 1240 × 1140 | 8.90ms | 1.58ms | 10.56ms |

The extra work was about 1.5–1.6ms per full refresh in this replay. Actual savings depend on how often scrolling reuses the bitmap. No scrolling fix has been applied.
