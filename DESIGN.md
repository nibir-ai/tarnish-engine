# Tarnished desktop

The [sidebar](crates/browser/src/ui/sidebar.rs) puts navigation, the address field, shortcuts and tabs on the left. The document uses the full height of the window. The [new tab](docs/new-tab.png) keeps the existing landscape, wordmark, bookmarks and history. Both the artwork and shortcuts can be disabled in Settings.

## Browser controls

Dimensions are egui points. The sidebar opens at 248 and can be resized from 208 to 500 while leaving at least 380 for the rest of the window. Ctrl+B collapses it to a 60-point column and places navigation above the page. Windows narrower than 720 use this layout automatically.

* The 38-point navigation row holds back, forward, reload or stop, home, split and menu. Buttons have tooltips and a visible keyboard focus ring.
* The [address field](crates/browser/src/ui/address.rs) shows the host and port of an unedited web address in the expanded sidebar. Focusing a web address selects the full URL. Typing in a new tab moves the editor to a floating field above up to five local matches.
* Four shortcut tiles open bookmarks, history, downloads and page colors. The footer contains sidebar, file, inspector and settings controls.
* Pinned tabs sit above the new tab button. The selected tab has a lighter background. A gold mark identifies members of a [split view](docs/split-view.png), and the focused pane has a gold outline.
* Library panels use the remaining workspace width. When less than 660 points remain, the library fills that space and the inspector docks below the document.

## Styling and assets

The [Zen source notes](assets/zen/README.md) map the native port to its upstream files. [chrome.css](assets/zen/chrome.css) supplies sizing and dark theme values to the build. [icons.rs](crates/browser/src/icons.rs) draws the controls and defines the gold accent. The sidebar tint uses this accent independently of the page color setting. See [artwork](docs/artwork.md) for the landscape, launcher icon and typeface.

The [offline sample](crates/browser/src/tour.html) and [inspector](docs/inspector.png) exercise the same document and console tools used on web pages.
