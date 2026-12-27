# The armillary

[![Rotating brass rings around a sword and an ASCII globe](armillary.gif)](../crates/browser/examples/armillary.rs)

The name Tarnish takes its cue from the Tarnished in *Elden Ring*. The sword and celestial instrument are original geometry. [Ryoku](https://ryoku.dev/) inspired the combination of blackletter, warm metal and a dark horizon.

The [Rust renderer](../crates/browser/examples/armillary.rs) projects a sphere onto a grid of monospaced characters. Longitude advances once per loop. A fixed light and a procedural surface choose the character and brightness of each cell. The rings are tilted circles, drawn in two passes to occlude their far halves behind the globe.

All 96 frames use one palette. Unchanged pixels become transparent in later frames. Keeping the landscape and lettering fixed lets the GIF encoder reuse most of the canvas.

## Rebuild the banner

The title uses [Grenze Gotisch](https://github.com/google/fonts/tree/main/ofl/grenzegotisch), distributed here under the [SIL Open Font License](../assets/type/OFL.txt). The character grid uses a local copy of Noto Sans Mono. Adjust its path for your system.

```sh
cargo run --release --locked --example armillary -- \
  assets/type/GrenzeGotisch.ttf \
  /usr/share/fonts/noto/NotoSansMono-Regular.ttf \
  docs/armillary.gif
```

The animation is a documentation asset. Browser startup never invokes the generator.
