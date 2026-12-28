# Zen desktop UI sources

The native shell adapts [Zen Browser desktop at 7b33ee9](https://github.com/zen-browser/desktop/tree/7b33ee9f281524f408ed9c57a6f502b4f33955a4) under the [Mozilla Public License 2.0](../../LICENSE).

* [chrome.css](chrome.css) collects the Linux single-toolbar declarations from `src/zen/common/styles/{zen-theme,zen-omnibox}.css` and `src/zen/tabs/zen-tabs/vertical-tabs.css`. It resolves dark colors from `src/zen/tokens/{theme,components/browser,components/browser-toolbar,components/urlbar}.tokens.json` and the spacing and width defaults from `prefs/zen/{theme,view}.yaml`. Each property has one value. The browser build converts these pixel and RGB literals to native constants.
* [sidebar.rs](../../crates/browser/src/ui/sidebar.rs) ports the expanded and collapsed toolbox, tab ordering, separator and footer layout from vertical-tabs.css and `src/browser/base/content/zen-sidebar-icons.inc.xhtml`. The two-stop sidebar tint uses the custom gradient angle from `src/zen/spaces/ZenGradientGenerator.mjs`. The shortcut tiles and footer invoke Tarnished commands. The tabs belong to the current window.
* [split.rs](../../crates/browser/src/ui/split.rs) ports the spacing, selected pane outline and shadow from `src/zen/split-view/zen-split-view.css` and `src/zen/common/styles/zen-browser-container.css`.
* [address.rs](../../crates/browser/src/ui/address.rs) ports the floating bar geometry from `src/zen/common/modules/ZenUIManager.mjs` (updateTabsToolbar) and the floating-on-type behavior from `prefs/zen/zen-urlbar.yaml`. Suggestions use local profile data.

No Firefox runtime or upstream checkout is required at build time. Tarnished supplies the native icons, artwork, fonts and application identity. The separately licensed Nucleo and SF assets are excluded.
