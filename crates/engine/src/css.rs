//! Tokenization and selector matching use Servo crates. We choose origins,
//! specificity, source order, inheritance and conversion to layout values here.
use cosmic_text::{Align, Family, Weight};
use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser, Token,
};
use scraper::{ElementRef, selector::Simple};
use selectors::{
    matching,
    parser::{ParseRelative, SelectorList},
};
use std::{borrow::Cow, collections::HashMap, rc::Rc};
use taffy::prelude::*;
pub type Color = [u8; 4];

struct Declaration {
    image: Option<String>,
    name: String,
    value: String,
    important: bool,
}
struct Declarations;
impl<'i> DeclarationParser<'i> for Declarations {
    type Declaration = Declaration;
    type Error = ();
    fn parse_value(
        &mut self,
        name: CowRcStr<'i>,
        p: &mut Parser<'i>,
        _: &ParserState,
    ) -> Result<Declaration, ParseError<()>> {
        let start = p.position();
        let mut before_bang = None;
        let mut important = false;
        while let Ok(token) = p.next() {
            if matches!(token, Token::Delim('!')) {
                before_bang = p.slice(start..p.position()).strip_suffix('!');
                p.expect_ident_matching("important")?;
                p.expect_exhausted()?;
                important = true;
                break;
            }
        }
        let value = before_bang
            .unwrap_or_else(|| p.slice_from(start))
            .trim()
            .to_owned();
        let image = if name.eq_ignore_ascii_case("background")
            || name.eq_ignore_ascii_case("background-image")
        {
            Parser::new(&value)
                .expect_url()
                .ok()
                .filter(|raw| raw.len() <= 8192)
                .map(|s| s.to_string())
        } else {
            None
        };
        Ok(Declaration {
            image,
            name: if name.starts_with("--") {
                name.to_string()
            } else {
                name.to_ascii_lowercase()
            },
            value,
            important,
        })
    }
}
impl AtRuleParser<'_> for Declarations {
    type Prelude = ();
    type AtRule = Declaration;
    type Error = ();
}
impl QualifiedRuleParser<'_> for Declarations {
    type Prelude = ();
    type QualifiedRule = Declaration;
    type Error = ();
}
impl RuleBodyItemParser<'_, Declaration, ()> for Declarations {
    fn parse_qualified(&self) -> bool {
        false
    }
    fn parse_declarations(&self) -> bool {
        true
    }
}
fn declarations(p: &mut Parser) -> Vec<Declaration> {
    RuleBodyParser::new(p, &mut Declarations)
        .flatten()
        .collect()
}
struct Rule {
    list: SelectorList<Simple>,
    declarations: Vec<Declaration>,
    author: bool,
    media: Vec<Vec<Media>>,
}

#[derive(Clone, Copy, Default)]
struct Media {
    min: Option<f32>,
    max: Option<f32>,
}
impl Media {
    fn matches(self, width: f32) -> bool {
        self.min.is_none_or(|min| width >= min) && self.max.is_none_or(|max| width <= max)
    }
    fn parse(s: &str) -> Option<Self> {
        let mut query = Self::default();
        for part in s.trim().split(" and ") {
            let part = part.trim();
            if matches!(part, "screen" | "all" | "only screen") {
                continue;
            }
            let (key, value) = part.strip_prefix('(')?.strip_suffix(')')?.split_once(':')?;
            let value = value.trim();
            let length = || {
                Units {
                    em: 16.,
                    viewport: [0.; 2],
                }
                .px(value)
            };
            match key.trim() {
                "min-width" => query.min = Some(length()?),
                "max-width" => query.max = Some(length()?),
                "prefers-color-scheme" if value == "light" => {}
                _ => return None,
            }
        }
        Some(query)
    }
}
struct Rules(bool, usize);
impl<'i> AtRuleParser<'i> for Rules {
    type Prelude = Vec<Media>;
    type AtRule = Vec<Rule>;
    type Error = ();
    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        p: &mut Parser<'i>,
    ) -> Result<Vec<Media>, ParseError<()>> {
        if self.1 < 8 && name.eq_ignore_ascii_case("layer") {
            while p.next().is_ok() {}
            return Ok(vec![Media::default()]);
        }
        if self.1 >= 8 || !name.eq_ignore_ascii_case("media") {
            return Err(ParseError::unexpected_token());
        }
        let start = p.position();
        while p.next().is_ok() {}
        let conditions: Vec<_> = p
            .slice_from(start)
            .to_ascii_lowercase()
            .split(',')
            .filter_map(Media::parse)
            .take(16)
            .collect();
        if conditions.is_empty() {
            return Err(ParseError::unexpected_token());
        }
        Ok(conditions)
    }
    fn parse_block(
        &mut self,
        conditions: Vec<Media>,
        _: &ParserState,
        p: &mut Parser<'i>,
    ) -> Result<Vec<Rule>, ParseError<()>> {
        let rules = StyleSheetParser::new(p, &mut Rules(self.0, self.1 + 1))
            .flatten()
            .flatten()
            .take(8192)
            .map(|mut rule| {
                rule.media.push(conditions.clone());
                rule
            })
            .collect();
        Ok(rules)
    }
}
impl<'i> QualifiedRuleParser<'i> for Rules {
    type Prelude = SelectorList<Simple>;
    type QualifiedRule = Vec<Rule>;
    type Error = ();
    fn parse_prelude(&mut self, p: &mut Parser<'i>) -> Result<Self::Prelude, ParseError<()>> {
        SelectorList::parse(&scraper::selector::Parser, p, ParseRelative::No)
            .map_err(|_| ParseError::unexpected_token())
    }
    fn parse_block(
        &mut self,
        list: Self::Prelude,
        _: &ParserState,
        p: &mut Parser<'i>,
    ) -> Result<Vec<Rule>, ParseError<()>> {
        Ok(vec![Rule {
            list,
            declarations: declarations(p),
            author: self.0,
            media: vec![],
        }])
    }
}

#[derive(Clone, Copy)]
pub struct Font {
    pub size: f32,
    pub leading: f32,
    pub weight: Weight,
    pub italic: bool,
    pub family: Family<'static>,
    pub color: Color,
    pub underline: bool,
    pub align: Option<Align>,
    pub pre: bool,
    pub nowrap: bool,
    pub markers: bool,
}
impl Default for Font {
    fn default() -> Self {
        Self {
            size: 16.,
            leading: 1.3,
            weight: Weight::NORMAL,
            italic: false,
            family: Family::Serif,
            color: [0, 0, 0, 255],
            underline: false,
            align: None,
            pre: false,
            nowrap: false,
            markers: true,
        }
    }
}
#[derive(Clone, Copy)]
pub struct Background {
    pub repeat: [bool; 2],
    pub position: [f32; 2],
    pub fraction: [f32; 2],
}
impl Default for Background {
    fn default() -> Self {
        Self {
            repeat: [true; 2],
            position: [0.; 2],
            fraction: [0.; 2],
        }
    }
}
impl Background {
    fn parse(&mut self, value: &str, units: Units) {
        let mut parser = Parser::new(value);
        let rest = if parser.expect_url().is_ok() {
            &value[parser.position().byte_index()..]
        } else {
            value
        };
        let mut coords = Vec::new();
        for token in rest
            .split('/')
            .next()
            .unwrap_or("")
            .split_ascii_whitespace()
        {
            match token {
                "repeat-x" => self.repeat = [true, false],
                "repeat-y" => self.repeat = [false, true],
                "no-repeat" => self.repeat = [false; 2],
                "repeat" => self.repeat = [true; 2],
                "left" | "right" | "top" | "bottom" | "center" => coords.push(token),
                s if ratio(s).is_some() || units.px(s).is_some() => coords.push(token),
                _ => {}
            }
        }
        if coords.is_empty() {
            return;
        }
        if coords.len() == 1 {
            coords.push("center");
        }
        if matches!(coords[0], "top" | "bottom") || matches!(coords[1], "left" | "right") {
            coords.swap(0, 1);
        }
        for (i, coord) in coords.iter().take(2).enumerate() {
            self.fraction[i] = match *coord {
                "center" => 0.5,
                "right" | "bottom" => 1.,
                _ => ratio(coord).unwrap_or(0.),
            };
            self.position[i] = units.px(coord).unwrap_or(0.);
        }
    }
}
#[derive(Clone)]
pub struct Computed {
    pub image: Option<String>,
    pub tile: Background,
    pub atomic_inline: bool,
    pub layout: Style,
    pub inline: bool,
    pub font: Font,
    pub background: Color,
    pub border_color: Option<Color>,
    pub radius: f32,
    pub shrink: bool,
    pub clipped: bool,
    pub invisible: bool,
    pub vars: Variables,
}
pub type Variables = Rc<HashMap<String, String>>;

// Limit both work and output, including repeated references and cycles.
fn substitute(
    input: &str,
    vars: &Variables,
    stack: &mut Vec<String>,
    fuel: &mut usize,
) -> Option<String> {
    if stack.len() > 16 || input.len() > 16384 {
        return None;
    }
    let mut value = String::new();
    let mut rest = input;
    while let Some((prefix, body)) = rest.split_once("var(") {
        *fuel = fuel.checked_sub(1)?;
        let mut level = 0;
        let end = body.find(|c| {
            match c {
                '(' => level += 1,
                ')' if level == 0 => return true,
                ')' => level -= 1,
                _ => {}
            }
            false
        })?;
        let (key, fallback) = body[..end]
            .split_once(',')
            .map_or((&body[..end], None), |(k, v)| (k, Some(v)));
        let key = key.trim();
        if !key.starts_with("--") {
            return None;
        }
        let expanded = vars
            .get(key)
            .and_then(|raw| {
                if stack.iter().any(|k| k == key) {
                    return None;
                }
                stack.push(key.to_owned());
                let resolved = substitute(raw, vars, stack, fuel);
                stack.pop();
                resolved
            })
            .or_else(|| substitute(fallback?.trim(), vars, stack, fuel))?;
        if value.len() + prefix.len() + expanded.len() > 16384 {
            return None;
        }
        value.push_str(prefix);
        value.push_str(&expanded);
        rest = &body[end + 1..];
    }
    value.push_str(rest);
    Some(value)
}

#[derive(Default)]
pub struct Cascade {
    pub reader: bool,
    rules: Vec<Rule>,
    global: Vec<usize>,
    tags: HashMap<String, Vec<usize>>,
    classes: HashMap<String, Vec<usize>>,
    ids: HashMap<String, Vec<usize>>,
}
impl Cascade {
    pub fn new() -> Self {
        let mut result = Self::default();
        result.extend(include_str!("ua.css"), false);
        result
    }
    pub fn extend(&mut self, s: &str, author: bool) {
        self.extend_from(s, author, None);
    }
    pub fn extend_from(&mut self, s: &str, author: bool, base: Option<&url::Url>) {
        let mut parser = Parser::new(s);
        use selectors::parser::Component;
        for mut rule in StyleSheetParser::new(&mut parser, &mut Rules(author, 0))
            .flatten()
            .flatten()
            .take(16384usize.saturating_sub(self.rules.len()))
        {
            if let Some(base) = base {
                for declaration in &mut rule.declarations {
                    if let Some(path) = &declaration.image {
                        declaration.image = base.join(path).ok().map(|u| u.to_string());
                    }
                }
            }
            let i = self.rules.len();
            // The rightmost compound must match this element. The full
            // selector still decides ancestry, pseudo-classes and specificity.
            for selector in rule.list.slice() {
                let mut bucket = None;
                for part in selector.iter() {
                    match part {
                        Component::ID(id) => {
                            bucket = Some((&mut self.ids, id.0.to_string()));
                            break;
                        }
                        Component::Class(class) => {
                            bucket = Some((&mut self.classes, class.0.to_string()));
                            break;
                        }
                        Component::LocalName(tag) => {
                            bucket = Some((&mut self.tags, tag.lower_name.0.to_string()));
                        }
                        _ => {}
                    }
                }
                if let Some((map, name)) = bucket {
                    map.entry(name).or_default().push(i);
                } else {
                    self.global.push(i);
                    break;
                }
            }
            self.rules.push(rule);
        }
    }
    fn candidates(&self, el: ElementRef) -> Vec<usize> {
        let mut result = self.global.clone();
        let tag = el.value().name();
        if let Some(ids) = self.tags.get(tag) {
            result.extend(ids);
        }
        if tag.bytes().any(|b| b.is_ascii_uppercase())
            && let Some(ids) = self.tags.get(&tag.to_ascii_lowercase())
        {
            result.extend(ids);
        }
        if let Some(ids) = el.value().id().and_then(|id| self.ids.get(id)) {
            result.extend(ids);
        }
        for class in el.value().classes() {
            if let Some(ids) = self.classes.get(class) {
                result.extend(ids);
            }
        }
        result.sort_unstable();
        result.dedup();
        result
    }
    pub fn compute(
        &self,
        el: ElementRef,
        inherited: (Font, &Variables),
        viewport: [f32; 2],
    ) -> Computed {
        let (parent, vars) = inherited;
        let s = if self.reader {
            ""
        } else {
            el.attr("style").unwrap_or_default()
        };
        let inline = declarations(&mut Parser::new(s));
        let mut order = Vec::new();
        let mut caches = matching::SelectorCaches::default();
        let mut context = matching::MatchingContext::new(
            matching::MatchingMode::Normal,
            None,
            &mut caches,
            matching::QuirksMode::NoQuirks,
            matching::NeedsSelectorFlags::No,
            matching::MatchingForInvalidation::No,
        );
        for idx in self.candidates(el) {
            let rule = &self.rules[idx];
            if !rule
                .media
                .iter()
                .all(|group| group.iter().any(|m| m.matches(viewport[0])))
            {
                continue;
            }
            let specificity = rule
                .list
                .slice()
                .iter()
                .filter(|s| matching::matches_selector(s, 0, None, &el, &mut context))
                .map(|s| s.specificity())
                .max();
            if let Some(score) = specificity {
                for d in &rule.declarations {
                    order.push(((d.important, rule.author, score), d));
                }
            }
        }
        for d in &inline {
            order.push(((d.important, true, u32::MAX), d));
        }
        order.sort_by_key(|item| item.0);
        let mut vars = vars.clone();
        for (_, d) in &order {
            if d.name.starts_with("--")
                && d.value.len() <= 16384
                && (vars.len() < 2048 || vars.contains_key(&d.name))
            {
                Rc::make_mut(&mut vars).insert(d.name.clone(), d.value.clone());
            }
        }
        let image = order
            .iter()
            .rev()
            .find_map(|(_, d)| {
                if let Some(path) = &d.image {
                    Some(Some(path.clone()))
                } else if d.name == "background" || d.name == "background-image" {
                    Some(None)
                } else {
                    None
                }
            })
            .flatten();
        let mut fuel = 128usize;
        let values: Vec<_> = order
            .into_iter()
            .filter_map(|(_, d)| {
                if d.name.starts_with("--") {
                    return None;
                }
                let value = if d.value.contains("var(") {
                    Cow::Owned(
                        substitute(&d.value, &vars, &mut vec![], &mut fuel)?.to_ascii_lowercase(),
                    )
                } else if d.value.bytes().any(|b| b.is_ascii_uppercase()) {
                    Cow::Owned(d.value.to_ascii_lowercase())
                } else {
                    Cow::Borrowed(d.value.as_str())
                };
                Some((d.name.as_str(), value))
            })
            .collect();
        let mut out = Computed {
            atomic_inline: false,
            tile: Background::default(),
            image,
            vars,
            clipped: false,
            invisible: false,
            layout: Style {
                display: Display::Block,
                box_sizing: BoxSizing::ContentBox,
                ..Default::default()
            },
            font: parent,
            inline: true,
            background: [0; 4],
            border_color: None,
            radius: 0.,
            shrink: false,
        };
        let mut units = Units {
            em: parent.size,
            viewport,
        };
        for (name, v) in &values {
            let px = match *name {
                "font-size" => units.resolve(v),
                "font" => shorthand_font(v).and_then(|(size, _, _)| units.resolve(size)),
                _ => None,
            };
            if let Some(value) = px {
                out.font.size = value.clamp(1., 384.);
            }
        }
        units.em = out.font.size;
        if matches!(el.value().name(), "img" | "svg" | "table" | "td") {
            for name in ["width", "height"] {
                if let Some(v) = el.attr(name) {
                    out.property(name, v, units);
                }
            }
        }
        if matches!(el.value().name(), "td" | "th" | "div" | "p" | "tr")
            && let Some(align) = el.attr("align")
        {
            out.property("text-align", &align.to_ascii_lowercase(), units);
        }
        if !self.reader
            && let Some(bg) = el.attr("bgcolor")
        {
            out.property("background", bg, units);
        }
        for (name, v) in values {
            out.property(name, &v, units);
        }
        out
    }
}
fn number(value: &str) -> Option<f32> {
    value
        .parse::<f32>()
        .ok()
        .filter(|x| x.is_finite() && x.abs() <= 1_000_000.)
}
fn ratio(s: &str) -> Option<f32> {
    number(s.strip_suffix('%')?).map(|v| v * 0.01)
}
#[derive(Clone, Copy)]
struct Units {
    em: f32,
    viewport: [f32; 2],
}
impl Units {
    fn px(self, s: &str) -> Option<f32> {
        for (suffix, factor) in [
            ("rem", 16.),
            ("em", self.em),
            ("px", 1.),
            ("pt", 4. / 3.),
            ("vw", self.viewport[0] * 0.01),
            ("vh", self.viewport[1] * 0.01),
        ] {
            if let Some(n) = s.strip_suffix(suffix) {
                return Some((number(n)? * factor).clamp(-100_000., 100_000.));
            }
        }
        number(s)
    }
    fn resolve(self, s: &str) -> Option<f32> {
        ratio(s).map(|v| v * self.em).or_else(|| self.px(s))
    }
    fn len<T: FromLength + FromPercent>(self, s: &str) -> Option<T> {
        ratio(s)
            .map(T::from_percent)
            .or_else(|| self.px(s).map(T::from_length))
    }
    fn dim<T: FromLength + FromPercent + TaffyAuto>(self, s: &str) -> Option<T> {
        if s == "auto" {
            Some(auto())
        } else {
            self.len(s)
        }
    }
}
fn color(s: &str) -> Option<Color> {
    use cssparser_color::{Color as Parsed, RgbaLegacy, hsl_to_rgb, hwb_to_rgb};
    let s = if let Some(body) = s.strip_prefix("light-dark(") {
        let mut depth = 0;
        let end = body.find(|ch| {
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => return true,
                _ => {}
            }
            false
        })?;
        body[..end].trim()
    } else {
        s
    };
    let c = match Parsed::parse(&mut Parser::new(s)).ok()? {
        Parsed::Rgba(c) => c,
        Parsed::Hsl(h) => {
            let (r, g, b) = hsl_to_rgb(
                h.hue.unwrap_or(0.) / 360.,
                h.saturation.unwrap_or(0.),
                h.lightness.unwrap_or(0.),
            );
            RgbaLegacy::from_floats(r, g, b, h.alpha.unwrap_or(1.))
        }
        Parsed::Hwb(h) => {
            let (r, g, b) = hwb_to_rgb(
                h.hue.unwrap_or(0.) / 360.,
                h.whiteness.unwrap_or(0.),
                h.blackness.unwrap_or(0.),
            );
            RgbaLegacy::from_floats(r, g, b, h.alpha.unwrap_or(1.))
        }
        _ => return None,
    };
    Some([c.red, c.green, c.blue, (c.alpha * 255.).round() as u8])
}
fn shorthand_font(value: &str) -> Option<(&str, Option<&str>, &str)> {
    let mut rest = value;
    while !rest.is_empty() {
        let (word, tail) = rest.split_once(char::is_whitespace)?;
        rest = tail.trim_start();
        let (size, leading) = word
            .split_once('/')
            .map_or((word, None), |(s, l)| (s, Some(l)));
        if ["px", "pt", "em", "%", "vw", "vh"]
            .iter()
            .any(|u| size.ends_with(u))
        {
            return Some((size, leading, rest));
        }
    }
    None
}
fn edges<T: Copy>(v: &str, parse: impl Fn(&str) -> Option<T>) -> Option<Rect<T>> {
    let mut parts = v.split_ascii_whitespace();
    let top = parse(parts.next()?)?;
    let right = match parts.next() {
        Some(x) => parse(x)?,
        None => top,
    };
    let bottom = match parts.next() {
        Some(x) => parse(x)?,
        None => top,
    };
    let left = match parts.next() {
        Some(x) => parse(x)?,
        None => right,
    };
    parts.next().is_none().then_some(Rect {
        top,
        right,
        bottom,
        left,
    })
}
fn side<T>(r: &mut Rect<T>, k: &str, v: T) {
    match k {
        "left" => r.left = v,
        "right" => r.right = v,
        "top" => r.top = v,
        "bottom" => r.bottom = v,
        _ => {}
    }
}
impl Computed {
    fn property(&mut self, k: &str, v: &str, u: Units) {
        let s = &mut self.layout;
        let f = &mut self.font;
        match k {
            "display" => {
                s.display = match v {
                    "none" => Display::None,
                    "flex" | "inline-flex" => Display::Flex,
                    "grid" | "inline-grid" => Display::Grid,
                    "block" | "inline" | "inline-block" | "flow-root" | "list-item" | "table" => {
                        Display::Block
                    }
                    _ => return,
                };
                self.inline = v == "inline";
                self.atomic_inline = matches!(v, "inline-block" | "inline-flex" | "inline-grid");
            }
            "box-sizing" => {
                s.box_sizing = if v == "border-box" {
                    BoxSizing::BorderBox
                } else {
                    BoxSizing::ContentBox
                }
            }
            "color" => {
                if let Some(c) = color(v) {
                    f.color = c
                }
            }
            "background" => {
                self.tile = Background::default();
                self.tile.parse(v, u);
                self.background = color(v).unwrap_or([0; 4]);
            }
            "background-position" | "background-repeat" => self.tile.parse(v, u),
            "background-color" => {
                if let Some(c) = color(v) {
                    self.background = c
                }
            }
            "font" => {
                if let Some((size, leading, family)) = shorthand_font(v) {
                    let prefix = v.split_once(size).map_or("", |(p, _)| p);
                    f.italic = prefix.contains("italic");
                    f.weight = Weight::NORMAL;
                    for word in prefix.split_whitespace() {
                        if word == "bold" {
                            f.weight = Weight::BOLD;
                        } else if let Ok(n) = word.parse() {
                            f.weight = Weight(n);
                        }
                    }
                    self.property("font-family", family, u);
                    if let Some(leading) = leading {
                        self.property("line-height", leading, u);
                    }
                }
            }
            "font-weight" => {
                f.weight = match v {
                    "bold" | "bolder" => Weight::BOLD,
                    "normal" => Weight::NORMAL,
                    _ => v.parse().map(Weight).unwrap_or(f.weight),
                }
            }
            "font-style" => f.italic = matches!(v, "italic" | "oblique"),
            "font-family" => {
                f.family = if v.contains("mono") {
                    Family::Monospace
                } else if v.contains("serif") && !v.contains("sans") {
                    Family::Serif
                } else {
                    Family::SansSerif
                }
            }
            "line-height" => {
                if let Some(n) = number(v).or_else(|| u.resolve(v).map(|n| n / u.em)) {
                    f.leading = n.clamp(0.25, 10.)
                }
            }
            "white-space" => {
                f.pre = v.starts_with("pre");
                f.nowrap = matches!(v, "pre" | "nowrap");
            }
            "list-style" | "list-style-type" => {
                f.markers = !v.split_whitespace().any(|s| s == "none")
            }
            "visibility" => self.invisible = matches!(v, "hidden" | "collapse"),
            "clip" => {
                self.clipped = v.starts_with("rect(")
                    && v.chars().filter(char::is_ascii_digit).all(|ch| ch == '0')
            }
            "clip-path" => self.clipped = v == "inset(50%)",
            "margin-inline" | "margin-block" => {
                if let Some(r) = edges(v, |x| u.dim(x)) {
                    if k == "margin-inline" {
                        s.margin.left = r.top;
                        s.margin.right = r.right;
                    } else {
                        s.margin.top = r.top;
                        s.margin.bottom = r.right;
                    }
                }
            }
            "padding-inline" | "padding-block" => {
                if let Some(r) = edges(v, |x| u.len(x)) {
                    if k == "padding-inline" {
                        s.padding.left = r.top;
                        s.padding.right = r.right;
                    } else {
                        s.padding.top = r.top;
                        s.padding.bottom = r.right;
                    }
                }
            }
            "text-align" => {
                f.align = match v {
                    "center" => Some(Align::Center),
                    "right" | "end" => Some(Align::Right),
                    "left" | "start" => Some(Align::Left),
                    _ => None,
                }
            }
            "text-decoration" | "text-decoration-line" => f.underline = v.contains("underline"),
            "margin" => {
                if let Some(r) = edges(v, |x| u.dim(x)) {
                    s.margin = r
                }
            }
            "padding" => {
                if let Some(r) = edges(v, |x| u.len(x)) {
                    s.padding = r
                }
            }
            "border-width" => {
                if let Some(r) = edges(v, |x| u.len(x)) {
                    s.border = r
                }
            }
            "border-color" => self.border_color = color(v),
            "border-radius" => {
                if let Some(r) = u.resolve(v) {
                    self.radius = r.max(0.)
                }
            }
            "border" | "border-top" | "border-bottom" | "border-left" | "border-right" => {
                let w = if v == "none" {
                    zero()
                } else {
                    v.split_ascii_whitespace()
                        .find_map(|x| u.len(x))
                        .unwrap_or(length(1.0_f32))
                };
                if k == "border" {
                    s.border = Rect {
                        top: w,
                        left: w,
                        right: w,
                        bottom: w,
                    }
                } else {
                    side(&mut s.border, &k[7..], w)
                }
                if let Some(c) = v.split_ascii_whitespace().find_map(color) {
                    self.border_color = Some(c);
                }
            }
            "width" | "inline-size" => {
                self.shrink = matches!(v, "max-content" | "fit-content");
                if let Some(d) = u.dim(v) {
                    s.size.width = d
                }
            }
            "height" | "block-size" => {
                if let Some(d) = u.dim(v) {
                    s.size.height = d
                }
            }
            "max-width" | "max-inline-size" => {
                if let Some(d) = u.dim(v) {
                    s.max_size.width = d
                }
            }
            "max-height" => {
                if let Some(d) = u.dim(v) {
                    s.max_size.height = d
                }
            }
            "min-width" | "min-inline-size" => {
                if let Some(d) = u.dim(v) {
                    s.min_size.width = d
                }
            }
            "min-height" => {
                if let Some(d) = u.dim(v) {
                    s.min_size.height = d
                }
            }
            "gap" | "column-gap" | "row-gap" => {
                if let Some(value) = u.len(v) {
                    if k != "column-gap" {
                        s.gap.height = value;
                    }
                    if k != "row-gap" {
                        s.gap.width = value;
                    }
                }
            }
            "flex-direction" => {
                s.flex_direction = match v {
                    "column" => FlexDirection::Column,
                    "row-reverse" => FlexDirection::RowReverse,
                    "column-reverse" => FlexDirection::ColumnReverse,
                    _ => FlexDirection::Row,
                }
            }
            "flex-wrap" => {
                if v == "wrap" {
                    s.flex_wrap = FlexWrap::Wrap
                }
            }
            "flex" | "flex-grow" => {
                if let Some(n) = v.split_whitespace().next().and_then(number) {
                    s.flex_grow = n;
                    if k == "flex" {
                        s.flex_basis = zero()
                    }
                }
            }
            "flex-shrink" => {
                if let Some(n) = number(v) {
                    s.flex_shrink = n
                }
            }
            "flex-basis" => {
                if let Some(n) = u.dim(v) {
                    s.flex_basis = n
                }
            }
            "align-items" => {
                s.align_items = match v {
                    "center" => Some(AlignItems::Center),
                    "start" | "flex-start" => Some(AlignItems::Start),
                    "end" | "flex-end" => Some(AlignItems::End),
                    "stretch" => Some(AlignItems::Stretch),
                    _ => None,
                }
            }
            "justify-content" => {
                s.justify_content = match v {
                    "center" => Some(JustifyContent::Center),
                    "end" | "flex-end" => Some(JustifyContent::End),
                    "space-between" => Some(JustifyContent::SpaceBetween),
                    "space-around" => Some(JustifyContent::SpaceAround),
                    "space-evenly" => Some(JustifyContent::SpaceEvenly),
                    _ => None,
                }
            }
            "grid-template-columns" => {
                let repeated;
                let spec = if let Some((count, tracks)) = v
                    .strip_prefix("repeat(")
                    .and_then(|s| s.strip_suffix(')'))
                    .and_then(|s| s.split_once(','))
                {
                    let Ok(n) = count.trim().parse::<usize>() else {
                        return;
                    };
                    if n > 64 || tracks.len() > 1024 {
                        return;
                    }
                    repeated = format!("{} ", tracks.trim()).repeat(n);
                    &repeated
                } else {
                    v
                };
                s.grid_template_columns = spec
                    .split_whitespace()
                    .take(128)
                    .filter_map(|x| {
                        if let Some(n) = x.strip_suffix("fr") {
                            Some(fr(number(n)?))
                        } else {
                            u.len(x)
                        }
                    })
                    .collect()
            }
            _ => {
                if let Some(key) = k.strip_prefix("margin-")
                    && let Some(value) = u.dim(v)
                {
                    side(&mut s.margin, key, value)
                } else if let Some(key) = k.strip_prefix("padding-")
                    && let Some(value) = u.len(v)
                {
                    side(&mut s.padding, key, value)
                }
            }
        }
    }
}

/// Only initial imports with unconditional or screen media are supported.
pub fn imports(sheet: &str, base: &url::Url) -> Vec<url::Url> {
    let mut urls = vec![];
    let mut p = Parser::new(sheet);
    while let Ok(Token::AtKeyword(name)) = p.next() {
        if name.eq_ignore_ascii_case("charset") {
            while !matches!(p.next(), Ok(Token::Semicolon) | Err(_)) {}
            continue;
        }
        if !name.eq_ignore_ascii_case("import") || urls.len() >= 16 {
            break;
        }
        let Ok(path) = p.expect_url_or_string() else {
            break;
        };
        let mut apply = true;
        while let Ok(t) = p.next() {
            match t {
                Token::Semicolon => break,
                Token::Ident(s)
                    if s.eq_ignore_ascii_case("screen") || s.eq_ignore_ascii_case("all") => {}
                _ => apply = false,
            }
        }
        if apply
            && let Ok(url) = base.join(&path)
            && url.as_str().len() <= 8192
        {
            urls.push(url);
        }
    }
    urls
}
