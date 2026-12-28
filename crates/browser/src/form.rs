use crate::loader::validate_web;
use eframe::egui::*;
use std::sync::atomic::{AtomicU64, Ordering};
use tarnish_engine::{Action, PageInfo, QueryControl, QueryForm};
use url::Url;

pub struct Search {
    pub index: usize,
    spec: QueryForm,
    text: String,
    id: Id,
    focus: bool,
}
impl Search {
    pub fn new(origin: &Url, index: usize, spec: QueryForm) -> Option<Self> {
        if validate_web(&spec.action).is_err()
            || spec.action.origin() != origin.origin()
            || spec.key.is_empty()
            || spec.key.len() > 128
            || spec.initial.len() > 1024
            || spec.controls.len() > 40
            || spec.max_length > 2048
        {
            return None;
        }
        // Do not share egui's cursor or undo history with another page or tab.
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        Some(Self {
            index,
            id: Id::new(("site-query", SERIAL.fetch_add(1, Ordering::Relaxed))),
            text: spec.initial.clone(),
            spec,
            focus: true,
        })
    }
    pub fn edited(&self) -> bool {
        self.text != self.spec.initial
    }
    pub fn typed_query(&self) -> Option<String> {
        // Only a fresh, user-entered search can be offered to another provider.
        // Never derive the terms from the resulting URL or a hidden control.
        (matches!(self.spec.key.as_str(), "q" | "query" | "search")
            && self.spec.initial.is_empty()
            && !self.text.trim().is_empty())
        .then(|| self.text.clone())
    }
    pub fn address(&self, button: Option<usize>) -> Option<Url> {
        let mut url = self.spec.action.clone();
        url.set_query(None);
        let mut submit = false;
        let mut field = false;
        {
            let mut pairs = url.query_pairs_mut();
            for (index, control) in self.spec.controls.iter().enumerate() {
                match control {
                    QueryControl::Hidden(k, v) => {
                        pairs.append_pair(k, v);
                    }
                    QueryControl::Field if !field => {
                        pairs.append_pair(&self.spec.key, &self.text);
                        field = true;
                    }
                    QueryControl::Field => return None,
                    QueryControl::Submit(k, v) if !submit && button.is_none_or(|n| n == index) => {
                        if !k.is_empty() {
                            pairs.append_pair(k, v);
                        }
                        submit = true;
                    }
                    QueryControl::Submit(..) => {}
                }
            }
        }
        (field
            && url.as_str().len() <= 8192
            && (button.is_none() || submit)
            && validate_web(&url).is_ok())
        .then_some(url)
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        page: &PageInfo,
        viewport: Rect,
        zoom: f32,
        scroll: f32,
        dark: bool,
    ) -> bool {
        let Some(region) = page
            .regions
            .iter()
            .find(|r| r.action == Action::Search(self.index))
        else {
            return false;
        };
        let [x, y, w, h] = region.rect;
        let rect =
            Rect::from_min_size(viewport.min + vec2(x, y - scroll) * zoom, vec2(w, h) * zoom);
        if !rect.is_finite()
            || !rect.intersects(viewport)
            || rect.width() < 12.
            || rect.height() < 8.
        {
            return false;
        }
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.set_clip_rect(ui.clip_rect().intersect(viewport).intersect(rect));
        child.painter().rect_filled(
            rect,
            2.,
            if dark {
                Color32::from_gray(32)
            } else {
                Color32::WHITE
            },
        );
        let focus = std::mem::take(&mut self.focus);
        if focus {
            child.memory_mut(|m| m.request_focus(self.id));
        }
        let mut output = TextEdit::singleline(&mut self.text)
            .id(self.id)
            .char_limit(self.spec.max_length)
            .desired_width(rect.width())
            .min_size(rect.size())
            .margin(Margin::symmetric((6. * zoom) as i8, 0))
            .vertical_align(Align::Center)
            .frame(false)
            .font(FontId::proportional((h * 0.56).clamp(12., 22.) * zoom))
            .text_color(if dark {
                Color32::WHITE
            } else {
                Color32::from_rgb(25, 32, 37)
            })
            .show(&mut child);
        if focus && !output.response.changed() {
            output
                .state
                .cursor
                .set_char_range(Some(text::CCursorRange::select_all(&output.galley)));
            output.state.store(ui.ctx(), self.id);
        }
        let field = output.response;
        let border = if field.has_focus() {
            Stroke::new(2_f32, crate::icons::ACCENT)
        } else {
            Stroke::new(1_f32, Color32::from_gray(150))
        };
        child
            .painter()
            .rect_stroke(rect, 2., border, StrokeKind::Inside);
        if field.has_focus() {
            let msg = format!(
                "Search {}  ·  Your terms will appear in the URL",
                self.spec.action.origin().ascii_serialization()
            );
            let p = ui.painter().with_clip_rect(viewport);
            let pos = viewport.left_bottom() - vec2(0., 26.);
            let galley = p.layout_no_wrap(
                msg,
                FontId::proportional(12.5),
                Color32::from_rgb(20, 60, 70),
            );
            if rect.bottom() < pos.y {
                p.rect_filled(
                    Rect::from_min_size(pos, vec2(galley.size().x + 20., 26.)),
                    3.,
                    Color32::from_rgb(229, 236, 237),
                );
                p.galley(pos + vec2(10., 5.), galley, Color32::BLACK);
            }
        }
        field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_origin_search_is_encoded_and_declines_logins() {
        let url = Url::parse("https://example.org/").unwrap();
        let mut engine = tarnish_engine::Engine::parse(
            url.clone(),
            r#"
        <form action=/q><input type=hidden name=lang value=en><input type=search name=query placeholder=Search><button>Go</button></form>
        <form action='https://other.org/q'><input name=q></form>
        <form method=post><input name=q></form>
        <form><input name=q><button formmethod=post>Send</button></form>
        <form><input name=q><button formaction=/other>Send</button></form>
        <form><fieldset disabled><input name=q></fieldset></form>
        <form><input name=user><input type=password name=pass value=do-not-display></form>"#,
        );
        engine.load(Default::default(), false);
        let info = engine.layout(tarnish_engine::View::new(500, 300));
        assert_eq!(info.searches.len(), 1);
        assert!(
            info.regions
                .iter()
                .any(|r| r.action == tarnish_engine::Action::Search(0))
        );
        assert!(
            !serde_json::to_string(&info)
                .unwrap()
                .contains("do-not-display")
        );
        let spec = info.searches[0].clone();
        assert!(Search::new(&Url::parse("https://other.org/").unwrap(), 0, spec.clone()).is_none());
        let mut search = Search::new(&url, 0, spec).unwrap();
        assert_eq!(search.typed_query(), None);
        assert!(search.address(Some(99)).is_none());
        search.text = "a&b 100%".into();
        assert_eq!(search.typed_query().as_deref(), Some("a&b 100%"));
        assert_eq!(
            search.address(None).unwrap().as_str(),
            "https://example.org/q?lang=en&query=a%26b+100%25"
        );
    }
}

#[cfg(test)]
mod provider_tests {
    use super::*;
    #[test]
    fn html_search_replaces_the_query_without_replaying_post_controls() {
        let html = r#"<form action="/html/" name="x" method="post"><input type="text" name="q" value="old" id="search_form_input_homepage">
          <input type="hidden" name="token" value="private"><input type="submit" id="search_button_homepage"></form>"#;
        for host in ["html.duckduckgo.com", "unrelated.example"] {
            let url = Url::parse(&format!("https://{host}/html/?q=old")).unwrap();
            let mut engine = tarnish_engine::Engine::parse(url.clone(), html);
            engine.load(Default::default(), false);
            let info = engine.layout(tarnish_engine::View::new(800, 500));
            if host == "unrelated.example" {
                assert!(info.searches.is_empty());
                continue;
            }
            assert!(
                info.regions
                    .iter()
                    .any(|r| r.action == Action::Submit(0, 1))
            );
            let mut field = Search::new(&url, 0, info.searches[0].clone()).unwrap();
            field.text = "new & different".into();
            assert_eq!(
                field.address(Some(1)).unwrap().as_str(),
                "https://html.duckduckgo.com/html/?q=new+%26+different"
            );
        }
    }
}
