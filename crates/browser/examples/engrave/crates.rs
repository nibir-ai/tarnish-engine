use super::{display, publish};
use std::fmt::Write;

const FRAME: &str = r##"
<style>
@keyframes lift{to{transform:translateY(-14px)}}
@keyframes sweep{from{transform:translateY(-24px)}to{transform:translateY(21px)}}
.lift{animation:lift 3.2s ease-in-out alternate infinite}
.sweep{animation:sweep 3s ease-in-out alternate infinite}
</style>
<path class="gilt" opacity=".7" d="M36 13H13V36M584 13H607V36M36 199H13V176M584 199H607V176"/>
<path class="gilt" d="M556 61L578 39M558 39H578V59"/>
<circle cx="123" cy="104" r="103" fill="url(#glow)" opacity=".5"/>
"##;

fn panes(out: &mut String) {
    out.push_str(r##"<g transform="translate(124 73)">
       <g id="pane">
         <path d="M-85 0L0-41 85 0V7L0 49-85 7Z" fill="url(#metal)" stroke="#paper"/>
         <path d="M-85 0L0-41 85 0 0 42Z" fill="#paper" stroke="#ink" stroke-width="2"/>
         <path d="M-79 0L0-37 78 0 0 38Z" fill="url(#silk)" opacity=".56"/>
         <path d="M-60 12L23-29" class="gilt"/>
         <circle cx="-63" r="2.6" fill="#gold"/><circle cx="-55" cy="-4" r="2.6" fill="#ink"/><circle cx="-47" cy="-8" r="2.6" fill="#ink"/>
       </g>
       <use xlink:href="#pane" y="63"/>
       <g class="lift" style="animation-delay:-1s"><use xlink:href="#pane" y="35"/></g>
       <g class="lift">
         <use xlink:href="#pane"/><path d="M-23 3L0-9 23 3 0 15Z" fill="#gold"/>
         <path d="M17 12L32 4M0 27L41 7" class="fine"/>
       </g>
    </g>"##);
}

// Project a 7 by 7 raster onto a diamond. The lit cells form the initial.
fn pixels(out: &mut String) {
    out.push_str(
        r##"<g transform="translate(125 106)"><g id="voxel">
      <path fill="currentColor" stroke="#paper" d="M-12 0L0-6 12 0 0 6Z"/>
      <path fill="currentColor" opacity=".6" d="M-12 0L0 6V20L-12 14Z"/>
      <path fill="currentColor" opacity=".23" d="M12 0L0 6V20L12 14Z"/>
      <path class="fine" d="M-12 0V14L0 20 12 14V0M0 6V20" opacity=".35"/>
    </g>"##,
    );
    for row in 0..7 {
        for col in 0..7 {
            let (x, y) = ((col - row) * 12, (col + row - 6) * 6);
            let raised = (row == 1 && (1..6).contains(&col)) || (col == 3 && (1..6).contains(&row));
            let (class, ink, h) = if raised {
                ("lift", "#gold", 12)
            } else {
                ("", "#muted", 0)
            };
            draw!(
                out,
                r##"<g transform="translate({x} {})" color="{ink}"><g class="{class}"><use xlink:href="#voxel"/></g></g>"##,
                y - h
            );
        }
    }
    out.push_str(r##"<g class="sweep"><path d="M-94-12L0-59 94-12 0 35Z" class="gilt" stroke-dasharray="4 3"/>
      <use xlink:href="#star" transform="translate(0 36) scale(.75)"/></g></g>"##);
}

pub fn links() -> std::io::Result<()> {
    for (name, title) in [("browser", "Browser"), ("engine", "Renderer")] {
        let mut out = String::from(FRAME);
        if name == "browser" {
            panes(&mut out)
        } else {
            pixels(&mut out)
        }
        display(&mut out, title, 241, 113, 77);
        draw!(
            out,
            r#"<text x="245" y="159" class="label" style="font-size:21px;letter-spacing:1px">crates/{name}</text>"#
        );
        publish(name, title, 620, 212, out)?;
    }
    Ok(())
}
