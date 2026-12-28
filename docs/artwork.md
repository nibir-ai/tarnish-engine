# Tarnished artwork

The browser takes its name from the Tarnished in *Elden Ring*. The [new tab landscape](../assets/landscape.jpg) is an original ImageGen illustration of a traveller overlooking a ruined aqueduct. The [generation prompt](../assets/landscape-prompt.txt) is also embedded in the JPEG. The browser loads the scene from the executable. The title uses the bundled [Grenze Gotisch](../assets/type/OFL.txt). The [launcher icon](../assets/tarnish.svg) pairs a broken solar disk with a point of light.

## Archived engravings

[Ryoku](https://ryoku.dev/) inspired the blackletter, engraved surfaces and use of motion in the original README. The sentinel, buildings, instruments and dragons are original vector drawings.

The [Rust example](../crates/browser/examples/engrave) composes the drawings into eleven pairs of standalone SVGs. These archived illustrations come in ink and parchment versions. Each file contains its own paths, lettering and CSS. Animations stop when the viewer requests reduced motion. The browser executable never invokes this example.

### Rebuild

From the workspace root, run the following command with the locked dependencies.

```sh
cargo run --locked --example engrave
```

Use `cargo run --locked --example engrave -- --check` to compare the committed SVGs against the output without writing any files.

Edit the drawings and geometry in [the example directory](../crates/browser/examples/engrave). Rebuild before committing the corresponding files under [art](art). The output needs no installed fonts or network connection to regenerate once Cargo has the dependencies.

### How the drawings work

| Plate | Construction |
| --- | --- |
| [Vigil](art/vigil-dark.svg) | [Layered armor, mail and feathers](../crates/browser/examples/engrave/sentinel.svg.in) sit in front of [procedural ridges, a rotating eclipse and moving reflections](../crates/browser/examples/engrave/dusk.rs). |
| [Book](art/book-dark.svg), [globe](art/orbit-dark.svg) and [key](art/key-dark.svg) | The book mirrors a single page around the binding. The globe samples a lit hemisphere at 24 longitudes, using an ASCII ramp for the surface. The key repeats a pierced lobe around a central boss. |
| [Forge](art/forge-dark.svg) | The hammer pivots at its handle. An impact flash and a spray of sparks meet the edge of the blade. |
| [Nave](art/nave-dark.svg) | Six pairs of arches recede toward a rose window. The floor grid converges at the same vanishing point. |
| [Browser](art/browser-dark.svg) and [renderer](art/engine-dark.svg) | Stacked panes and a projected grid of pixel columns link to the respective crates. |
| [Raven](art/raven-dark.svg) and [balance](art/balance-dark.svg) | Overlapping quills form the wing. The balance pans counter-rotate as the beam tips. |
| [Wyrms](art/wyrms-dark.svg) | Each row of scales follows the tangent of a curved spine. Scales narrow toward the sides of the neck. A reflection places the second dragon across the seal. |

The generator outlines display lettering from the bundled [Grenze Gotisch](https://github.com/google/fonts/tree/main/ofl/grenzegotisch) under the [SIL Open Font License](../assets/type/OFL.txt). Body text, source links and terminal commands stay in Markdown.
