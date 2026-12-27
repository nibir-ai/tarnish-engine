# Using Tarnish

## Start browsing

Open **Tarnish** from the Linux applications menu or run `~/.local/bin/tarnish` after installation. Select **Inside Tarnish** to exercise an interactive local page. Type an address, an absolute local file path or a search. Submitted searches use DuckDuckGo by default. Settings also let you choose Wikipedia, Brave Search and URLs only.

| Action | Control |
| --- | --- |
| Focus address, new tab, close tab | Ctrl+L, Ctrl+T, Ctrl+W |
| Next tab, previous tab, restore closed tab | Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+Shift+T |
| Open a private window | Ctrl+Shift+N |
| Back, forward, reload | Alt+Left, Alt+Right, Ctrl+R |
| Stop loading | Click the stop button in the toolbar |
| Find text, next match, previous match | Ctrl+F, Enter, Shift+Enter |
| Select and copy page text | Drag or Ctrl+A, then Ctrl+C |
| Switch Reader View | F9 |
| Zoom in, out or reset | Ctrl+plus, Ctrl+minus, Ctrl+0 |
| Toggle bookmark, show bookmarks, history | Ctrl+D, Ctrl+Shift+B, Ctrl+H |
| Downloads, prepare a download of the current URL | Ctrl+J, Ctrl+S |
| Open passwords, open settings | Ctrl+Shift+P, Ctrl+comma |
| Inspect elements and console | F12 |
| Focus page actions and activate | Tab, Shift+Tab, Enter |
| Open a link in a new tab | Ctrl+click or middle-click |

## Search forms

Click the field on a page and type. Enter uses the default submit button. Clicking a named button includes that button in the request. Escape discards the edit. The current implementation supports a single text or search input on a same-origin GET form. It rejects POST, password inputs, destination overrides and unsupported control combinations. Terms can appear in the address, history and logs.

On a page that supplies a same-origin redirect for browsers with scripts disabled, Tarnish offers to follow it. If you just entered a query in an initially blank search field, the bar can also offer to retry with your chosen search provider. This takes a separate click and forwards only the typed terms. The option is absent when address-bar search is disabled.

## When a page looks incomplete

1. Open the shield. The request log shows loading times, blocked requests, cache hits and unavailable resources. The shield count includes hidden elements. Toggle protection only if you trust the current origin. A normal profile remembers the exception.
2. Use **F9** for a simpler view of articles. It reuses the current document and strips most navigation and author formatting. Link-heavy sites and app shells can have little useful text to extract.
3. On Linux, trusted HTTPS origins can use **Allow experimental scripts this session** in the shield panel. The permission expires when the browser closes. Tarnish runs a subset of classic scripts. It skips sites with a detected script-restricting policy, integrity-tagged scripts and cross-origin scripts. Modules, general DOM compatibility, authenticated workflows and client-side apps remain incomplete.

Tarnish uses [adblock-rust](https://github.com/brave/adblock-rust), EasyList, EasyPrivacy and uBlock community data. It compares network requests and hides supported matching elements. It does not run the uBlock Origin extension or emulate all its features. See [filter data, attribution and update instructions](../assets/filters/README.md).

## Passwords and files

* **Passwords** creates an encrypted local vault in the normal profile. Choose a unique passphrase of at least 16 characters. The vault supports generating, adding, editing, searching, copying and deleting test logins, changing the passphrase and saving encrypted backups. No autofill, background credential capture, cloud recovery or sync is provided. The clipboard may retain copies.
* **Downloads** accepts an HTTP or HTTPS file address and an optional SHA-256 value. Right-click a link, choose **Download link**, then explicitly choose **Save to Downloads**. Three transfers can run at once. Queued and active transfers can be cancelled. Pause keeps the connection open. Retry starts over. Files use unique names and never launch automatically. The manager does not send session cookies.

## Headless tools

```sh
./target/release/tarnish about:tarnish --screenshot tour.png --size 1200x820
./target/release/tarnish about:tarnish --dump
./target/release/tarnish crates/browser/tests/fixture.html --scripts --dump
./target/release/tarnish https://example.com --network --screenshot example.png
./target/release/tarnish https://example.com --web-scripts --network --dump
./target/release/tarnish 'https://en.wikipedia.org/wiki/Rust_(programming_language)' --reader --screenshot article.png
```

The dump on stdout includes rendered elements, basic semantic roles, searchable lines, selected computed values, anchors, hit rectangles and console messages. The network report goes to stderr. Headless captures wait for supported resources to finish. Use repeated `--click X,Y` arguments for scripted controls identified in the dump. The local-file permission `--scripts` is distinct from the session permission `--web-scripts` for the initial HTTPS origin.
