# Tarnish content filtering data

Retrieved 27 December 2026. The original text lists remain here for inspection and rebuilding. Their licenses are independent of the application source license. The included [GPL version 3](COPYING) applies to these copies.

* The EasyList authors at [EasyList](https://easylist.to/) publish [EasyList](https://easylist.to/easylist/easylist.txt) and [EasyPrivacy](https://easylist.to/easylist/easyprivacy.txt). The first lines record the version and upstream commit. Tarnish uses the GPL option of the [EasyList license](https://easylist.to/pages/licence.html).
* The uBlock Origin project and its contributors publish [uAssets](https://github.com/uBlockOrigin/uAssets/tree/master/filters) under their [upstream license](https://github.com/uBlockOrigin/uAssets/blob/master/LICENSE). The four root lists for filters, privacy, badware and unbreak carry an added `ubo-` filename prefix. Included desktop files keep their original names. The mobile include is inactive.

The build script reads the desktop branches of these sources, expands local includes and compiles supported rules with [adblock-rust](https://github.com/brave/adblock-rust). The serialized table is linked into Tarnish. Runtime code accepts no external serialized filter tables. Unsupported rules may be omitted or behave differently. Tarnish has no uBlock scriptlet engine, procedural cosmetic filtering, HTML response rewriting, redirect resources, dynamic firewall or extension UI.

For behavior comparisons see [uBlock Origin traffic processing](https://github.com/gorhill/uBlock/blob/master/src/js/traffic.js), [cosmetic filtering](https://github.com/gorhill/uBlock/blob/master/src/js/cosmetic-filtering.js) and the [filter syntax guide](https://github.com/gorhill/uBlock/wiki/Static-filter-syntax). Tarnish's Rust code uses its own browser request broker and renderer. The application includes community list data and no uBlock extension code. This is an independent project.

## Refresh

Run from the workspace root. The first command only checks for updates. The second fetches again and replaces changed files after the full set downloads successfully. Review source changes and the license notices before redistribution. Upstream lists change often. New years, new includes or changed preprocessor expressions can require code review.

```sh
cargo run --locked --example update-filters
cargo run --locked --example update-filters -- --apply
cargo test --workspace --locked
cargo build --release --locked
```

These updates rely on HTTPS and structural checks. There is no signature verification, background updater or guarantee of freshness.
