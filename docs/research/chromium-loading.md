# How Chromium gets from navigation to an interactive document

This investigation traces the page loading failures seen in Tarnish. Chromium is a reference implementation for behavior. The browser continues to run Tarnish's Rust renderer, HTML parser, Boa contexts and network policy.

## Evidence and scope

The [Chromium source snapshot](https://github.com/chromium/chromium/tree/77bddbce61e17c2e3b92b2a4b40678a86760fb02) was sampled at 22 C++ files plus the license. REA 7.2.0 indexed that subset as a historical reference. Its source inventory is partial. The call sites below were inspected directly. A separate REA run exercised the installed Linux Chromium 159.0.8154.112 against a self-contained [document](../../crates/browser/tests/lifecycle/index.html). There is no assumption that the binary was built from the sampled commit.

| Question | Finding and source | Tarnish implementation and gap |
| --- | --- | --- |
| Which process commits the document? | [NavigationRequest](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/content/browser/renderer_host/navigation_request.cc#L7382) runs in the browser. [RenderFrameImpl](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/content/renderer/render_frame_impl.cc#L2362) receives a renderer-side commit. | [Session](../../crates/browser/src/ipc.rs) starts a child for a document. The parent selects the final URL and permissions. Tarnish does not implement Chromium's frame tree. |
| Can resources start before parsing finishes? | The [document loader](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/loader/document_loader.cc#L1377) accepts body bytes. Blink has a [preload scanner](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/html/parser/html_preload_scanner.cc#L1604) and a [resource fetcher](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/platform/loader/fetch/resource_fetcher.cc#L1434). | [Loader](../../crates/browser/src/loader.rs) buffers HTML before discovery. A streaming scanner and incremental parser remain open. |
| When can scripts see the document? | The [parser](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/html/parser/html_document_parser.cc#L637) marks it interactive. [Deferred scripts](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/script/html_parser_script_runner.cc#L481) run before [DOMContentLoaded](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/dom/document.cc#L8429). [Completion checks](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/dom/document.cc#L4602) gate the load event. | [Realm](../../crates/engine/src/script.rs) now runs regular scripts, transitions to interactive, evaluates deferred external scripts and standalone modules, dispatches DOMContentLoaded, transitions to complete and dispatches load. Web execution still begins after the first network batch. True parser blocking, module dependency graphs and async ordering remain open. |
| What happens when work arrives after load? | Blink handles [timers](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/scheduler/dom_timer.cc#L406) and [frame callbacks](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/dom/scripted_animation_controller.cc#L208) separately. | [Tarnish tasks](../../crates/engine/src/tasks.js) keep callbacks in their own realm. A tab worker sleeps until input or the next deadline. Frame callbacks approximate a 16 ms interval. An idle document with no scheduled callbacks does no polling. |
| How does a script receive data? | Blink separates its [fetch implementation](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/fetch/fetch_manager.cc) from lower-level resource transfers. | Tarnish [queues a promise](../../crates/engine/src/fetch.js), asks the parent to check the origin and transfer the response, then runs pending jobs in the renderer. Only a limited anonymous same-origin HTTPS GET path is implemented. |
| How does a DOM change become pixels? | Blink [updates styles](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/css/style_engine.cc#L4548), [runs layout and prepaint phases](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/core/frame/local_frame_view.cc#L2959) and [commits display items](https://github.com/chromium/chromium/blob/77bddbce61e17c2e3b92b2a4b40678a86760fb02/third_party/blink/renderer/platform/graphics/paint/paint_controller.cc#L834). | [Engine](../../crates/engine/src/lib.rs) snapshots the changed DOM and invalidates style and layout. Layout and rasterization still cover more of the page than necessary. |

## Reproduce the comparison

The [scenario](lifecycle.json) starts a temporary Chromium profile, waits for a button created by a timer and animation callback, clicks it, and waits for a class change. It captures the DOM, console and page errors. Use the locally installed Chromium path. Serve only the fixture folder in a terminal from the repository root.

```sh
python3 -m http.server 39173 --bind 127.0.0.1 --directory crates/browser/tests/lifecycle
```

Run the comparison in another terminal. Stop the fixture server after the capture.

```sh
rea validate-browser-scenario docs/research/lifecycle.json --json
rea capture-browser-scenario docs/research/lifecycle.json --detail complete --json
cargo test --locked -p tarnish --test browser scripted_startup_matches_the_chromium_lifecycle_fixture
```

The REA run recorded evidence `ev_ce7ed0f862fc3971833c4741a9d4c0855c165bdc0b700bf24293acc8c91b66a8`. All three actions completed and REA terminated its own Chromium process. Both browsers produced this final string.

```text
loading / interactive / module / promise / DOM / complete / load / edited
```

The Rust test also checks that disabling scripts leaves the document static. This fixture establishes behavior for one sequence. It does not measure overall Chromium compatibility. Chromium's full scheduler, V8, compositing, network service and extensions architecture remain outside the traced subset.

## Import follow-up

The [engine tests](../../crates/engine/tests/pipeline.rs) now exercise same-origin static dependencies with shared modules, re-exports, cycles and failed imports. The [HTTPS check](../verification.md#document-loading-investigation) covers the separate renderer and browser processes.

## Next test cases

1. Request a page with a delayed stylesheet, an independent image, a parser-blocking script and two deferred scripts. Measure the first styled frame and the event order separately.
2. Compare a two-column article containing a floated infobox and a navigation header using nested CSS. Capture the same viewport in each engine and compare element bounds.
3. Extend the [local HTTPS check](../verification.md#document-loading-investigation) with a dynamic form. Test cancellation when navigating during a transfer using synthetic data.
