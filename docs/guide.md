# Using Tarnished

## Start browsing

Open **Tarnished** from the Linux applications menu or run `~/.local/bin/tarnish` after installation. The [new tab](new-tab.png) focuses the address bar. Type an address, an absolute local file path or a search. As you type, up to five matches from your bookmarks and recent history appear locally. Choose a result with the arrow keys and Enter, or click it. Escape dismisses the list. Submitted searches use DuckDuckGo by default. Settings also let you choose Wikipedia, Brave Search and URLs only.

The sidebar shows the host and port for web pages. Click the address or press **Ctrl+L** to edit the full URL in a floating field. The copy button appears beside the host when there is room. The four buttons below the address open bookmarks, history and downloads or change page colors.

Drag the right edge of the sidebar to resize it. Press **Ctrl+B** or click the bottom-left sidebar button to switch between tab titles and icons. In a narrow window, Tarnished automatically shows icons and moves navigation above the page. Use the menu for commands that no longer fit.

The new tab shows your most recent bookmarks and visits. To keep the lists without the artwork, open **Settings** and turn off **Show landscape on new tabs**. To leave the workspace blank, turn off **Show new tab shortcuts**.

| Action | Control |
| --- | --- |
| Focus address, new tab, close tab | Ctrl+L, Ctrl+T, Ctrl+W |
| Next tab, previous tab, restore closed tab | Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+Shift+T |
| New window, private window | Ctrl+N, Ctrl+Shift+N |
| Open a local file, save a PDF | Ctrl+O, Ctrl+P |
| Duplicate tab, list all tabs | Ctrl+Shift+D, Ctrl+Shift+A |
| Jump to tabs 1 through 8, jump to the last tab | Ctrl+1 through Ctrl+8, Ctrl+9 |
| Side by side, stacked, grid, unsplit all | Ctrl+Alt+H, Ctrl+Alt+V, Ctrl+Alt+G, Ctrl+Alt+U |
| Open the menu, toggle fullscreen | F10, F11 |
| Back, forward, reload | Alt+Left, Alt+Right, Ctrl+R |
| Reload after clearing the response cache | Ctrl+Shift+R or Ctrl+F5 |
| Stop loading | Esc or the toolbar stop button |
| Find text, next match, previous match | Ctrl+F, Enter, Shift+Enter |
| Select and copy page text | Drag or Ctrl+A, then Ctrl+C |
| Switch Reader View | F9 |
| Zoom in, out or reset | Ctrl+plus, Ctrl+minus, Ctrl+0 or use Ctrl+wheel to zoom |
| Toggle bookmark, show bookmarks, history | Ctrl+D, Ctrl+Shift+B, Ctrl+H |
| Downloads, prepare a download of the current URL | Ctrl+J, Ctrl+S |
| Open passwords, open settings | Ctrl+Shift+P, Ctrl+comma |
| Inspect elements and console | F12 |
| Focus page actions and activate | Tab, Shift+Tab, Enter |
| Open a link in a new tab | Ctrl+click or middle-click |

Drag a tab up or down to reorder it. Pinned tabs stay above the new tab button. Middle-click a tab to close it. Right-click a tab to pin, duplicate or unload it. Drop a local file onto the window to open it. Normal windows share settings and site data. Optional session restore saves the primary window’s tabs, including pinned status. Additional windows and split layouts last for the current session.

## Split view

Use the **Split view** button in the toolbar to arrange up to four live tabs. The [split shortcuts follow Zen’s controls](https://docs.zen-browser.app/user-manual/split-view). Change their letters under **Settings → Split view shortcuts**. With a single tab, a layout shortcut opens a new tab beside it. With several tabs, it pairs the current tab with the next one.

* Drag a tab into the page and release it over a highlighted edge. You can also right-click a link and choose **Split link in new tab**.
* Click inside a pane to direct the address bar and keyboard to it. Select another tab to leave the group. Select any member to return.
* Drag a pane header to another pane’s top, bottom, left or right edge. Drag a divider to resize, or double-click it to recenter.
* Choose **Remove from split** at the right of a pane header to detach it or **Ctrl+Alt+U** to separate the entire group. Both actions keep the tabs open.

[See a split window](split-view.png)

## RAM budget

Open **Settings → RAM budget** and choose **2 GiB**, **4 GiB** or **Unlimited** (default). The panel shows recent resident memory for the browser and its child processes. A private window launched from the browser inherits the initial choice and then maintains its own settings.

Tarnished adds estimates for pending work and the proposed action to a recent memory sample. For example, it allows 192 MiB for a page load and 256 MiB for a new window. If the estimate exceeds your selection, the action is blocked. Choose **Cancel** or **Change settings**, then retry when there is room. There is no one-time override. Right-click a tab and choose **Unload page to free RAM** to release its renderer. If you edited the address or a supported form field, choose **Cancel** to keep your changes or **Discard edits and unload** to proceed. Unloading also clears any in-page script state.

This is an estimated budget. Shared memory can count more than once and running pages can grow between checks. If measured usage exceeds the budget, Tarnished warns and stops unfinished page loads. Already loaded documents stay open. The budget cannot guarantee a maximum resident size.

## Page colors

New profiles and private windows start with each site’s original colors. Existing profiles keep their saved choice. Use the moon or sun in the sidebar to switch web pages between dark and light. In narrow windows, use the page color command in the menu. **Settings → Page colors → Original** restores author colors. The choice applies across the profile. Tarnished adjusts text, backgrounds and borders while preserving image pixels and the browser interface. Check the original view if text over a background image becomes difficult to read.

## Extensions

1. Open **Menu → Extensions**. Enter the absolute path of an unpacked folder containing `manifest.json`. Try the [reading sample](../crates/browser/tests/extension) on `https://example.org/`.
2. Choose **Review folder** and check the sites it can access. Choose **Enable extension** only if you trust the files.
3. Reload an open page to apply the change. Reload again after disabling or removing an extension. Tarnished skips changed files on restart until you review them again.

Tarnished supports a subset of [Chrome Manifest V3 content scripts](https://developer.chrome.com/docs/extensions/develop/concepts/content-scripts) and [Edge extensions using that format](https://learn.microsoft.com/en-us/microsoft-edge/extensions/developer-guide/port-chrome-extension). Matching CSS works on HTTP and HTTPS pages. JavaScript needs explicit session permission for the HTTPS origin, Linux isolation and a page that passes script policy checks. Each extension gets separate JavaScript globals and shares the page DOM. Only the top-level document is supported, with isolated scripts running after loading. The runtime includes `chrome.runtime.getManifest()` and a small DOM API.

Install up to eight folders, each limited to 256 KiB of manifest and referenced code. Store installation, CRX packages, background workers, popups, requested browser permissions, extension storage and messaging are unsupported. Many extensions require those features.

## Print to PDF

Press **Ctrl+P** in a loaded document. Choose a new absolute filename ending in `.pdf` and select **Save PDF**. Keep the tab open until the save completes. Tarnished renders the live document at a fixed A4 width using its current colors and Reader View setting. Each sheet is a raster image. Text cannot be selected and page breaks can cut through lines. Exports are limited to 50 sheets and 32 MiB of compressed images. Use a PDF viewer for physical printing.

## Search forms

Click the field on a page and type. Enter uses the default submit button. Clicking a named button includes that button in the request. Escape discards the edit. Tarnished supports one editable text field, search field or text area on a same-origin GET form. Single-choice lists, checkboxes and radio buttons keep their initial values. You cannot change those values yet. Password fields, submit destination overrides and general POST submissions remain unsupported. Terms can appear in the address, history and logs.

On a page that supplies a same-origin redirect for browsers with scripts disabled, Tarnished offers to follow it. If you just entered a query in an initially blank search field, the bar can also offer to retry with your chosen search provider. This takes a separate click and forwards only the typed terms. The option is absent when address-bar search is disabled.

DuckDuckGo’s HTML results page has a special search control. It issues a fresh GET with the search text alone. It does not submit the site's POST form or use its pagination tokens. When results include a DuckDuckGo redirect wrapper, the browser shows and opens the underlying web URL on click.

## YouTube basic view

With site scripts off, open [YouTube](https://www.youtube.com/) and type a search. A basic view reads public video listings from the returned HTML. Click the title or thumbnail for the channel and description when available. This view has no video playback, sign-in or infinite scrolling. Some responses contain no listings. The view then offers a fresh search.

## When a page looks incomplete

If a script-dependent page returns no readable content, Tarnished offers to reload it, open site protection or start a new search. The new search field starts empty. It sends only what you type there to the named provider when you submit it. A verification page can still block access.

1. Open **Menu → Site protection**. The request log shows loading times, blocked requests, cache hits and unavailable resources. The count on the page information icon includes hidden elements. Toggle protection only if you trust the current origin. A normal profile remembers the exception.
2. Use **F9** for a simpler view of articles. It reuses the current document and strips most navigation and author formatting. Link-heavy sites and app shells can have little useful text to extract.
3. On Linux, trusted HTTPS origins can use **Allow experimental scripts this session** in the site protection panel. The permission expires when the browser closes. Tarnished supports a subset of classic scripts, modules with same-origin static imports, timers, animation callbacks and anonymous same-origin data requests. It skips sites with a detected script-restricting policy, integrity-tagged scripts and cross-origin scripts. Import maps, on-demand fetching of dynamic imports, general DOM compatibility, authenticated workflows and client-side apps remain incomplete. A page with scripts and no readable content or controls shows a notice with a shortcut to site protection.

Tarnished uses [adblock-rust](https://github.com/brave/adblock-rust), EasyList, EasyPrivacy and uBlock community data. It compares network requests and hides supported matching elements. It does not run the uBlock Origin extension or emulate all its features. See [filter data, attribution and update instructions](../assets/filters/README.md).

## Passwords and files

* **Passwords** creates an encrypted local vault in the normal profile. Choose a unique passphrase of at least 16 characters. The vault supports generating, adding, editing, searching, copying and deleting test logins, changing the passphrase and saving encrypted backups. No autofill, background credential capture, cloud recovery or sync is provided. The clipboard may retain copies.
* [**Downloads**](downloads.png) accepts an HTTP or HTTPS file address. Select **Verify SHA-256 checksum** to require a matching 64-digit hexadecimal digest. Right-click a link, choose **Download link**, then explicitly choose **Save to Downloads**. Three transfers can run at once. Queued and active transfers can be cancelled. Pause keeps the connection open. Retry starts over. Files use unique names and never launch automatically. The manager does not send session cookies.

## Headless tools

```sh
./target/release/tarnish about:tarnish --screenshot tour.png --size 1200x820
./target/release/tarnish about:tarnish --dump
./target/release/tarnish about:tarnish --dark --pdf tour.pdf
./target/release/tarnish https://example.org/ --light --extension crates/browser/tests/extension --dump
./target/release/tarnish crates/browser/tests/fixture.html --scripts --dump
./target/release/tarnish https://example.com --network --screenshot example.png
./target/release/tarnish https://example.com --web-scripts --network --dump
./target/release/tarnish 'https://en.wikipedia.org/wiki/Rust_(programming_language)' --reader --screenshot article.png
```

The dump on stdout includes rendered elements, basic semantic roles, searchable lines, selected computed values, anchors, hit rectangles and console messages. The network report goes to stderr. Headless captures wait for supported resources and allow up to 12 scheduled updates with a 300 ms callback budget at startup and after each click. Use repeated `--click X,Y` arguments for scripted controls identified in the dump. The local-file permission `--scripts` is distinct from the session permission `--web-scripts` for the initial HTTPS origin.

## Inspector

Press **F12** to inspect the current page. In short windows, switch between **Elements** and **Console**. For an offline example, open the inspector on a new tab and choose **Open sample page**. Select **Add paragraph**, then **Latest** to jump to the new element. **Reset** clears the sample paragraphs. [Open the full-size inspector capture](inspector.png).
