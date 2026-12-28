use crate::{Browser, HOME, Tab, loader};
use rune::{
    Align, Color, Cx, El, Icon, Key, KeyEvent, SurfaceFit, TextStyle, Tx, col, el, icon, row, text,
    text_input,
};
use tarnish_engine::Action;
use url::Url;

static LOGO: Icon = Icon::svg("Tarnished", include_str!("../../../assets/tarnish.svg"));
macro_rules! symbol {
    ($name:ident, $path:literal) => {
        static $name:Icon=Icon{name:stringify!($name),view:24.,body:concat!(
            r#"<path fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d=""#,
            $path,r#""/>"#)};
    }
}
symbol!(BACK, "M20 12H4M11 5L4 12L11 19");
symbol!(FORWARD, "M4 12H20M13 5L20 12L13 19");
symbol!(RELOAD, "M20 10A8 8 0 1 0 19 16M20 4V10H14");
symbol!(PLUS, "M4 12H20M12 4V20");
symbol!(CLOSE, "M5 5L19 19M5 19L19 5");
fn ink() -> Color {
    Color::srgb(0xf1ebda)
}
fn accent() -> Color {
    Color::srgb(0xe4c07a)
}
fn muted() -> Color {
    Color::srgb(0xbbb6a6)
}
fn surface() -> Color {
    Color::srgb(0x242421)
}
fn base() -> Color {
    Color::srgb(0x151614)
}
fn hover() -> Color {
    Color::srgb(0x3e382c)
}
fn button(
    label: &'static str,
    glyph: &'static Icon,
    enabled: bool,
    action: fn(&mut Browser),
) -> El {
    let node = el()
        .key(label)
        .label(label)
        .size(32., 32.)
        .center()
        .radius(5.)
        .child(icon(glyph, 18.).color(if enabled {
            ink()
        } else {
            Color::srgb(0x79786e)
        }));
    if enabled {
        node.hover_fill(hover()).focusable(true).on_press(action)
    } else {
        node
    }
}
fn add(s: &mut Browser) {
    if s.tabs.len() < 6 {
        s.tabs.push(Tab::new(Url::parse(HOME).unwrap()));
        s.switch(s.tabs.len() - 1);
    }
}
fn tabs(s: &Browser, w: f32) -> El {
    let mut strip = row()
        .w_full()
        .h(38.)
        .items_center()
        .px(8.)
        .gap(4.)
        .fill(Color::srgb(0x1a1b19));
    let width = ((w - 84.) / s.tabs.len() as f32).clamp(68., 220.);
    for (i, tab) in s.tabs.iter().enumerate() {
        let active = s.active == i;
        let name = if tab.title.is_empty() {
            "Loading…"
        } else {
            &tab.title
        };
        let mut item = row()
            .key(format!("tab-{i}"))
            .items_center()
            .h(32.)
            .w(width)
            .px(8.)
            .gap(7.)
            .radius(5.)
            .fill(if active {
                surface()
            } else {
                Color::TRANSPARENT
            })
            .child(icon(&LOGO, 17.))
            .child(
                text(name.to_string())
                    .grow(1.)
                    .shrink()
                    .color(if active { ink() } else { muted() })
                    .font(TextStyle::new(13., 500.))
                    .ellipsis("…"),
            );
        if s.tabs.len() > 1 {
            item = item.child(
                el().key(format!("close-{i}"))
                    .size(20., 20.)
                    .radius(4.)
                    .hover_fill(hover())
                    .center()
                    .child(icon(&CLOSE, 12.).color(muted()))
                    .label("Close tab")
                    .on_press(move |s: &mut Browser| s.close(i)),
            );
        }
        strip = strip.child(item.on_press(move |s: &mut Browser| s.switch(i)));
    }
    strip.child(button("New tab", &PLUS, s.tabs.len() < 6, add))
}
fn toolbar(s: &Browser) -> El {
    let tab = &s.tabs[s.active];
    row()
        .w_full()
        .h(46.)
        .items_center()
        .gap(4.)
        .px(10.)
        .fill(surface())
        .child(button("Back", &BACK, tab.position > 0, |s| s.go(-1)))
        .child(button(
            "Forward",
            &FORWARD,
            tab.position + 1 < tab.history.len(),
            |s| s.go(1),
        ))
        .child(button("Reload", &RELOAD, true, Browser::reload))
        .child(
            text_input(&s.location, TextStyle::new(14., 400.))
                .single_line()
                .key("url")
                .label("Address")
                .color(ink())
                .placeholder("Search DuckDuckGo or enter address", muted())
                .h(32.)
                .grow(1.)
                .shrink()
                .px(12.)
                .align_y(Align::Center)
                .radius(6.)
                .fill(base())
                .caret_color(accent())
                .on_edit(|s: &mut Browser| &mut s.location)
                .on_submit(
                    |s: &mut Browser, tx| match loader::address(s.location.text.trim()) {
                        Ok(url) => {
                            tx.blur();
                            s.navigate(url);
                        }
                        Err(e) => s.error = Some(e.to_string()),
                    },
                ),
        )
}
fn viewport(s: &Browser) -> El {
    let mut page = el()
        .key("page")
        .w_full()
        .grow(1.)
        .shrink()
        .min_h(0.)
        .fill(base())
        .clip_soft(0.)
        // Measure the content area after the platform window decorations.
        .on_drawn_layout_tx(|s: &mut Browser, [_, _, w, h], tx| {
            let mut view = s.view;
            view.width = w.round() as u32;
            view.height = h.round() as u32;
            view.scale = tx.scale();
            if view != s.view && view.pixels().is_some() {
                if s.trace {
                    eprintln!("viewport {w}x{h} @{}", view.scale);
                }
                s.view = view;
                s.request("resize");
            }
        })
        .on_wheel(|s: &mut Browser, ev, _| {
            s.scroll(-ev.dy);
            true
        })
        .on_press(Browser::click);
    if let Some(error) = &s.error {
        return page.center().child(text(error.clone()).color(ink()));
    }
    let Some(frame) = &s.frame else {
        return page.center().child(text("Loading…").color(muted()));
    };
    page = page.pixels_fit(&frame.pixels, SurfaceFit::Stretch);
    // The same form contract as the desktop browser. Overlay an editable field
    // at the largest search hit region, preserving the document scroll offset.
    if let Some(field) = &s.field
        && let Some(region) = frame
            .info
            .regions
            .iter()
            .filter(|r| r.action == Action::Search(field.index))
            .max_by(|a, b| (a.rect[2] * a.rect[3]).total_cmp(&(b.rect[2] * b.rect[3])))
    {
        let [x, y, w, h] = region.rect;
        let top = y - frame.view.scroll as f32;
        let index = field.index;
        page = page.child(
            text_input(&field.edit, TextStyle::new(16., 400.))
                .single_line()
                .key("page-field")
                .label("Page input")
                .size(w, h)
                .absolute(x, top)
                .align_y(Align::Center)
                .px(6.)
                .fill(Color::WHITE)
                .color(base())
                .border(2., accent())
                .on_edit_opt(|s: &mut Browser| s.field.as_mut().map(|f| &mut f.edit))
                .on_submit(move |s: &mut Browser, tx| {
                    tx.blur();
                    s.submit(index, None);
                }),
        );
    }
    page
}
pub fn view(s: &Browser, cx: &mut Cx<Browser>) -> El {
    col()
        .w_full()
        .h_full()
        .fill(base())
        .child(tabs(s, cx.window_size().0))
        .child(toolbar(s))
        .child(viewport(s))
}
pub fn key(s: &mut Browser, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Command('l') => {
            s.location.set_selection(0, s.location.text.len());
            tx.focus("url", false);
        }
        Key::Command('r') => s.reload(),
        Key::Command('t') => add(s),
        Key::Command('w') => s.close(s.active),
        Key::PageDown => s.scroll(s.view.height as f32 * 0.9),
        Key::PageUp => s.scroll(-(s.view.height as f32) * 0.9),
        Key::Down => s.scroll(40.),
        Key::Up => s.scroll(-40.),
        Key::Escape => tx.blur(),
        _ => return false,
    }
    true
}
