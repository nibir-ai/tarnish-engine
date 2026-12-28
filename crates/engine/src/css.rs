//! Tokenization and selector matching use Servo crates. We choose origins,
//! specificity, source order, inheritance and conversion to layout values here.
mod budget;
mod grid;
mod math;
pub(crate) mod report;
use cosmic_text::{Align, Family, Weight};
use cssparser::{
    AtRuleParser, CowRcStr, DeclarationParser, ParseError, Parser, ParserState,
    QualifiedRuleParser, RuleBodyItemParser, RuleBodyParser, StyleSheetParser, Token,
};
use report::Outcome;
use scraper::{ElementRef, selector::Simple};
use selectors::{
    matching,
    parser::{ParseRelative, SelectorList},
};
use std::cell::RefCell;
use std::{borrow::Cow, collections::HashMap, rc::Rc};
use taffy::{prelude::*, style::Overflow};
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
    clearfix: bool,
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
pub(crate) fn media_matches(media: &str, width: f32) -> bool {
    media.trim().is_empty()
        || media
            .to_ascii_lowercase()
            .split(',')
            .take(16)
            .filter_map(Media::parse)
            .any(|m| m.matches(width))
}
impl Media {
    fn matches(self, width: f32) -> bool {
        self.min.is_none_or(|min| width >= min) && self.max.is_none_or(|max| width <= max)
    }
    fn parse(s: &str) -> Option<Self> {
        let mut query = Self::default();
        let normalized = s.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
        for part in normalized.split(" and ") {
            let part = part.trim();
            if matches!(part, "screen" | "all" | "only screen") {
                continue;
            }
            let expr = part.strip_prefix('(')?.strip_suffix(')')?.trim();
            let (key, value) = if let Some(condition) = expr.split_once(':') {
                condition
            } else if let Some((left, right)) = expr.split_once(">=") {
                match (left.trim(), right.trim()) {
                    ("width", v) => ("min-width", v),
                    (v, "width") => ("max-width", v),
                    _ => return None,
                }
            } else if let Some((left, right)) = expr.split_once("<=") {
                match (left.trim(), right.trim()) {
                    ("width", v) => ("max-width", v),
                    (v, "width") => ("min-width", v),
                    _ => return None,
                }
            } else {
                return None;
            };
            let value = value.trim();
            let length = || {
                Units {
                    rem: 16.,
                    em: 16.,
                    viewport: [0.; 2],
                }
                .px(value)
            };
            match key.trim() {
                "min-width" => query.min = Some(length()?),
                "max-width" => query.max = Some(length()?),
                "prefers-color-scheme" if value == "light" => {}
                "prefers-reduced-motion" if value == "no-preference" => {}
                "hover" | "any-hover" if value == "hover" => {}
                "pointer" | "any-pointer" if value == "fine" => {}
                _ => return None,
            }
        }
        Some(query)
    }
}
struct Rules<'a> {
    author: bool,
    depth: usize,
    large_sheet: bool,
    // Absolute end in document order. Nested blocks share their parent's allowance.
    end: usize,
    budget: &'a mut budget::Budget,
    report: Option<&'a RefCell<report::CssReport>>,
}

// None ends the current rule list early. Errors still skip only the invalid rule.
type Batch = Option<Vec<Rule>>;
impl<'i> AtRuleParser<'i> for Rules<'_> {
    type Prelude = Vec<Media>;
    type AtRule = Batch;
    type Error = ();
    fn parse_prelude(
        &mut self,
        name: CowRcStr<'i>,
        p: &mut Parser<'i>,
    ) -> Result<Vec<Media>, ParseError<()>> {
        // Imports are handled by the resource loader. Layer blocks are parsed
        // but do not have layer ordering in the cascade.
        if let Some(report) = self.report
            && !["media", "import", "charset"]
                .iter()
                .any(|k| name.eq_ignore_ascii_case(k))
        {
            report
                .borrow_mut()
                .at_rule(&name, name.eq_ignore_ascii_case("layer"));
        }
        if self.depth >= budget::DEPTH {
            self.budget.warn("nesting depth", budget::DEPTH);
            return Err(ParseError::unexpected_token());
        }
        if name.eq_ignore_ascii_case("layer") {
            while p.next().is_ok() {}
            return Ok(vec![Media::default()]);
        }
        if !name.eq_ignore_ascii_case("media") {
            return Err(ParseError::unexpected_token());
        }
        let start = p.position();
        while p.next().is_ok() {}
        let conditions = self.budget.conditions(p.slice_from(start));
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
    ) -> Result<Batch, ParseError<()>> {
        let mut nested = Rules {
            author: self.author,
            depth: self.depth + 1,
            large_sheet: self.large_sheet,
            end: self.end.min(self.budget.rules + budget::BLOCK_RULES),
            budget: self.budget,
            report: self.report,
        };
        let rules = StyleSheetParser::new(p, &mut nested)
            .flatten()
            .map_while(|batch| batch)
            .flatten()
            .map(|mut rule| {
                rule.media.push(conditions.clone());
                rule
            })
            .collect();
        Ok(Some(rules))
    }
}
impl<'i> QualifiedRuleParser<'i> for Rules<'_> {
    type Prelude = (SelectorList<Simple>, bool);
    type QualifiedRule = Batch;
    type Error = ();
    fn parse_prelude(&mut self, p: &mut Parser<'i>) -> Result<Self::Prelude, ParseError<()>> {
        // A single selector list can be much larger than the retained selector
        // budget. Bound it before allocating the selector tree on large sheets.
        let mut checked;
        let p = if self.large_sheet {
            let start = p.position();
            while p.next().is_ok() {
                if p.slice_from(start).len() > budget::PRELUDE_BYTES {
                    self.budget
                        .warn("selector list bytes", budget::PRELUDE_BYTES);
                    return Err(ParseError::unexpected_token());
                }
            }
            checked = Parser::new(p.slice_from(start));
            &mut checked
        } else {
            p
        };
        // Unsupported dynamic pseudo-classes should not drop the static
        // members of a grouped rule (e.g. ".button, .button:hover").
        let start = p.position();
        let list = SelectorList::parse_forgiving(&scraper::selector::Parser, p, ParseRelative::No)
            .map_err(|_| ParseError::unexpected_token())?;
        let raw = p.slice_from(start);
        // Recognize the common empty clearing pseudo-element separately.
        // Never apply its colors, margins or other styles to the parent.
        if raw.trim_end().ends_with(":after")
            && let Some(parents) = raw
                .split(',')
                .map(|selector| {
                    let s = selector.trim();
                    s.strip_suffix("::after")
                        .or_else(|| s.strip_suffix(":after"))
                        .filter(|prefix| {
                            !prefix.is_empty() && !prefix.ends_with(char::is_whitespace)
                        })
                })
                .collect::<Option<Vec<_>>>()
            && let Ok(parents) = SelectorList::parse_forgiving(
                &scraper::selector::Parser,
                &mut Parser::new(&parents.join(",")),
                ParseRelative::No,
            )
        {
            return Ok((parents, true));
        }
        if raw.contains(":link") || raw.contains(":any-link") {
            // Preserve attribute strings and escaped identifiers. Treat links
            // uniformly without exposing a user's history to the cascade.
            let mut tokens = Parser::new(raw);
            let mut from = tokens.position();
            let mut output = String::new();
            loop {
                let pos = tokens.position();
                let Ok(token) = tokens.next_including_whitespace() else {
                    break;
                };
                if matches!(token, Token::Colon)
                    && tokens
                        .try_parse(|p| match p.next_including_whitespace()? {
                            Token::Ident(key) if matches!(&**key, "link" | "any-link") => Ok(()),
                            _ => Err(ParseError::<()>::unexpected_token()),
                        })
                        .is_ok()
                {
                    output.push_str(tokens.slice(from..pos));
                    output.push_str(":where(a,area)[href]");
                    from = tokens.position();
                }
            }
            output.push_str(tokens.slice_from(from));
            return SelectorList::parse_forgiving(
                &scraper::selector::Parser,
                &mut Parser::new(&output),
                ParseRelative::No,
            )
            .map(|list| (list, false))
            .map_err(|_| ParseError::unexpected_token());
        }
        Ok((list, false))
    }
    fn parse_block(
        &mut self,
        (list, clearfix): Self::Prelude,
        _: &ParserState,
        p: &mut Parser<'i>,
    ) -> Result<Batch, ParseError<()>> {
        if self.budget.rules >= self.end {
            if self.end == budget::RULES {
                self.budget.warn("document rules", budget::RULES);
            } else {
                self.budget.warn("block rules", budget::BLOCK_RULES);
            }
            return Ok(None);
        }
        let selectors = list.slice().len();
        if selectors > budget::SELECTORS - self.budget.selectors {
            self.budget.warn("selectors", budget::SELECTORS);
            return Ok(None);
        }
        let remaining = budget::DECLARATIONS - self.budget.declarations;
        let declarations: Vec<_> = RuleBodyParser::new(p, &mut Declarations)
            .flatten()
            .take(remaining + 1)
            .collect();
        if declarations.len() > remaining {
            self.budget.warn("declarations", budget::DECLARATIONS);
            return Ok(None);
        }
        if clearfix
            && !(declarations
                .iter()
                .any(|d| d.name == "clear" && d.value == "both")
                && declarations
                    .iter()
                    .any(|d| d.name == "display" && matches!(d.value.as_str(), "block" | "table"))
                && declarations.iter().any(|d| {
                    d.name == "content"
                        && matches!(d.value.as_str(), "\"\"" | "''" | "\" \"" | "' '")
                }))
        {
            return Ok(Some(vec![]));
        }
        self.budget.rules += 1;
        self.budget.selectors += selectors;
        self.budget.declarations += declarations.len();
        Ok(Some(vec![Rule {
            list,
            clearfix,
            declarations,
            author: self.author,
            media: vec![],
        }]))
    }
}

#[derive(Clone, Copy)]
pub struct Font {
    root_size: f32,
    pub size: f32,
    pub leading: f32,
    // Preserve inherited CSS lengths for line box alignment across font sizes.
    pub fixed_line_height: Option<f32>,
    // Accumulated inline baseline displacement, in CSS pixels, positive down.
    pub baseline_shift: f32,
    pub word_spacing: f32,
    pub weight: Weight,
    pub italic: bool,
    pub family: Family<'static>,
    pub color: Color,
    pub svg_fill: Option<Color>,
    pub underline: bool,
    pub align: Option<Align>,
    pub pre: bool,
    pub pre_line: bool,
    pub nowrap: bool,
    pub break_all: bool,
    pub break_word: bool,
    pub markers: bool,
}
impl Default for Font {
    fn default() -> Self {
        Self {
            size: 16.,
            root_size: 16.,
            leading: 1.3,
            fixed_line_height: None,
            baseline_shift: 0.,
            word_spacing: 0.,
            weight: Weight::NORMAL,
            italic: false,
            family: Family::Serif,
            color: [0, 0, 0, 255],
            svg_fill: None,
            underline: false,
            align: None,
            pre: false,
            pre_line: false,
            nowrap: false,
            break_all: false,
            break_word: false,
            markers: true,
        }
    }
}
#[derive(Clone, Copy)]
pub struct Background {
    pub dot: Option<(Color, f32)>,
    pub size: [f32; 2],
    pub repeat: [bool; 2],
    pub position: [f32; 2],
    pub fraction: [f32; 2],
}
impl Default for Background {
    fn default() -> Self {
        Self {
            dot: None,
            size: [0.; 2],
            repeat: [true; 2],
            position: [0.; 2],
            fraction: [0.; 2],
        }
    }
}
impl Background {
    // Two coincident stops produce a hard-edged circular dot. Split at
    // the outer commas so functional colors like rgba() remain intact.
    fn circle(value: &str, units: Units) -> Option<(Color, f32)> {
        let args = value.strip_prefix("radial-gradient(")?.strip_suffix(')')?;
        let (shape, stops) = args.split_once(',')?;
        let (first, last) = stops.rsplit_once(',')?;
        if shape.trim() != "circle" || !matches!(last.trim(), "transparent 0" | "transparent 0px") {
            return None;
        }
        let (ink, radius) = first.trim().rsplit_once(' ')?;
        let radius = units.px(radius)?;
        (radius > 0.).then_some((color(ink.trim())?, radius))
    }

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
#[derive(Clone, Copy, PartialEq)]
pub enum TablePart {
    None,
    Table,
    Caption,
    Group,
    Row,
    Cell { cols: usize, rows: usize },
}

#[derive(Clone, Copy, PartialEq)]
pub enum ObjectFit {
    Fill,
    Contain,
    Cover,
}

#[derive(Clone)]
pub struct Computed {
    pub table: TablePart,
    pub positioned: bool,
    pub object_fit: ObjectFit,
    pub translate: [[f32; 2]; 2],
    pub z_index: i32,
    pub vertical_align: Option<AlignSelf>,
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
            // Initial custom properties are invalid and trigger var() fallback.
            // An explicitly empty token list is valid and contributes no text.
            .filter(|raw| !raw.eq_ignore_ascii_case("initial"))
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
    budget: budget::Budget,
    pub(crate) report: Option<Box<RefCell<report::CssReport>>>,
    rules: Vec<Rule>,
    global: Vec<usize>,
    tags: HashMap<String, Vec<usize>>,
    classes: HashMap<String, Vec<usize>>,
    ids: HashMap<String, Vec<usize>>,
}
impl Cascade {
    pub fn with_report(enabled: bool) -> Self {
        let mut result = Self::default();
        result.extend(include_str!("ua.css"), false);
        result.report = enabled.then(Default::default);
        result
    }
    pub fn warnings(&self) -> impl Iterator<Item = String> + '_ {
        self.budget.warnings()
    }
    pub fn extend(&mut self, s: &str, author: bool) {
        self.extend_from(s, author, None);
    }
    pub fn extend_from(&mut self, s: &str, author: bool, base: Option<&url::Url>) {
        self.extend_media(s, author, base, None);
    }
    pub fn extend_media(
        &mut self,
        s: &str,
        author: bool,
        base: Option<&url::Url>,
        media: Option<&str>,
    ) {
        let conditions = media
            .filter(|m| !m.trim().is_empty())
            .map(|m| self.budget.conditions(m));
        if conditions.as_ref().is_some_and(Vec::is_empty) {
            return;
        }
        // Never truncate a sheet mid-token. A later small sheet can still fit.
        if s.len() > budget::BYTES - self.budget.bytes {
            self.budget.warn("stylesheet bytes", budget::BYTES);
            return;
        }
        self.budget.bytes += s.len();
        let mut parser = Parser::new(s);
        use selectors::parser::Component;
        let mut rules = Rules {
            author,
            depth: 0,
            large_sheet: s.len() > budget::PRELUDE_BYTES,
            end: budget::RULES,
            budget: &mut self.budget,
            report: self.report.as_deref(),
        };
        for mut rule in StyleSheetParser::new(&mut parser, &mut rules)
            .flatten()
            .map_while(|batch| batch)
            .flatten()
        {
            if let Some(group) = &conditions {
                rule.media.push(group.clone());
            }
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
                if matches!(selector.iter().next(), Some(Component::Invalid(_))) {
                    continue;
                }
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
        let mut clearfix = false;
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
                if rule.clearfix {
                    clearfix = true;
                    continue;
                }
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
            .filter_map(|((_, author, _), d)| {
                if d.name.starts_with("--") {
                    return None;
                }
                let value = if d.value.contains("var(") {
                    let Some(value) = substitute(&d.value, &vars, &mut vec![], &mut fuel) else {
                        if author && let Some(report) = &self.report {
                            report.borrow_mut().unresolved(&d.name);
                        }
                        return None;
                    };
                    Cow::Owned(value.to_ascii_lowercase())
                } else if d.value.bytes().any(|b| b.is_ascii_uppercase()) {
                    Cow::Owned(d.value.to_ascii_lowercase())
                } else {
                    Cow::Borrowed(d.value.as_str())
                };
                Some((d.name.as_str(), value, author))
            })
            .collect();
        let mut out = Computed {
            table: TablePart::None,
            positioned: false,
            object_fit: ObjectFit::Fill,
            translate: [[0.; 2]; 2],
            z_index: 0,
            vertical_align: None,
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
            rem: parent.root_size,
            em: parent.size,
            viewport,
        };
        for (name, v, author) in &values {
            let px = match *name {
                "font-size" => units.resolve(v),
                "font" => shorthand_font(v).and_then(|(size, _, _)| units.resolve(size)),
                _ => None,
            };
            if let Some(value) = px {
                out.font.size = value.clamp(1., 384.);
            } else if *author
                && *name == "font-size"
                && let Some(report) = &self.report
            {
                report.borrow_mut().declaration(name, v, Outcome::Value);
            }
        }
        units.em = out.font.size;
        // The root font declaration itself resolves rem against the initial
        // size. Its other properties and all descendants use the result.
        if el.value().name() == "html" && el.parent().and_then(ElementRef::wrap).is_none() {
            out.font.root_size = out.font.size;
            units.rem = out.font.size;
        }
        if matches!(el.value().name(), "img" | "svg" | "table" | "td" | "th") {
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
        let mut shift = 0.;
        for (name, v, author) in values {
            if name == "vertical-align" {
                // CSS 2.2 leaves the offsets to the UA. Use the parent's em
                // plus one CSS pixel to keep small scripts distinguishable.
                shift = match v.as_ref() {
                    "super" => -(parent.size / 3. + 1.),
                    "sub" => parent.size / 5. + 1.,
                    _ => 0.,
                };
            }
            let outcome = out.property(name, &v, units);
            if author && let Some(report) = &self.report {
                report.borrow_mut().declaration(name, &v, outcome);
            }
        }
        if let TablePart::Cell { cols, rows } = &mut out.table {
            let span = |name| {
                el.attr(name)
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(1)
            };
            *cols = span("colspan").max(1);
            *rows = span("rowspan");
        }
        if !out.positioned {
            out.layout.inset = auto();
            out.z_index = 0;
        } else if out.layout.position == Position::Absolute {
            out.inline = false;
            out.atomic_inline = false;
        } else if out.inline {
            out.inline = false;
            out.atomic_inline = true;
        }
        if clearfix && out.layout.display == Display::Block && !out.inline {
            out.layout.display = Display::FlowRoot;
        }
        if out.layout.float.is_floated() {
            out.inline = false;
            out.atomic_inline = false;
        }
        // The property is not inherited. Children of a raised inline still
        // use its displaced baseline as their starting point.
        out.font.baseline_shift = if out.inline {
            parent.baseline_shift + shift
        } else {
            0.
        };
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
    rem: f32,
    em: f32,
    viewport: [f32; 2],
}
impl Units {
    fn factor(self, suffix: &str) -> Option<f32> {
        let [w, h] = self.viewport;
        Some(match suffix {
            "rem" => self.rem,
            "em" => self.em,
            "px" => 1.,
            "pt" => 4. / 3.,
            "vw" | "dvw" | "svw" | "lvw" => w * 0.01,
            "vh" | "dvh" | "svh" | "lvh" => h * 0.01,
            "vmin" => w.min(h) * 0.01,
            "vmax" => w.max(h) * 0.01,
            _ => return None,
        })
    }
    fn px(self, s: &str) -> Option<f32> {
        if s.ends_with(')') {
            return math::pixels(self, s);
        }
        let pos = s.trim_end_matches(|c: char| c.is_ascii_alphabetic()).len();
        if pos == s.len() {
            return number(s);
        }
        Some((number(&s[..pos])? * self.factor(&s[pos..])?).clamp(-100_000., 100_000.))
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
// Whitespace inside a function such as minmax(0, 1fr) is not a track boundary.
fn components(value: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0;
    value
        .split(move |c: char| {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' if depth > 0 => depth -= 1,
                _ => {}
            }
            depth == 0 && c.is_ascii_whitespace()
        })
        .filter(|s| !s.is_empty())
}
fn edges<T: Copy>(v: &str, parse: impl Fn(&str) -> Option<T>) -> Option<Rect<T>> {
    let mut parts = components(v);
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
        "left" | "inline-start" => r.left = v,
        "right" | "inline-end" => r.right = v,
        "top" | "block-start" => r.top = v,
        "bottom" | "block-end" => r.bottom = v,
        _ => {}
    }
}
impl Computed {
    fn property(&mut self, k: &str, v: &str, u: Units) -> Outcome {
        let s = &mut self.layout;
        let f = &mut self.font;
        match k {
            "float" => {
                use taffy::style::Float;
                s.float = match v {
                    "left" | "inline-start" => Float::Left,
                    "right" | "inline-end" => Float::Right,
                    "none" => Float::None,
                    _ => return Outcome::Value,
                };
            }
            "clear" => {
                use taffy::style::Clear;
                s.clear = match v {
                    "left" | "inline-start" => Clear::Left,
                    "right" | "inline-end" => Clear::Right,
                    "both" => Clear::Both,
                    "none" => Clear::None,
                    _ => return Outcome::Value,
                };
            }
            "transform" | "translate" => {
                let axis = |v: &str| {
                    ratio(v)
                        .map(|n| [0., n])
                        .or_else(|| u.px(v).map(|n| [n, 0.]))
                };
                let (x, y) = if v == "none" {
                    ("0", "0")
                } else if k == "translate" {
                    v.split_once(' ').unwrap_or((v, "0"))
                } else if let Some((name, args)) =
                    v.strip_suffix(')').and_then(|s| s.split_once('('))
                {
                    match name {
                        "translatex" => (args, "0"),
                        "translatey" => ("0", args),
                        "translate" => args.split_once(',').unwrap_or((args, "0")),
                        "translate3d" => {
                            let Some((rest, z)) = args.rsplit_once(',') else {
                                return Outcome::Value;
                            };
                            if !matches!(z.trim(), "0" | "0px") {
                                return Outcome::Value;
                            }
                            let Some(pair) = rest.split_once(',') else {
                                return Outcome::Value;
                            };
                            pair
                        }
                        _ => return Outcome::Value,
                    }
                } else {
                    return Outcome::Value;
                };
                if let (Some(x), Some(y)) = (axis(x.trim()), axis(y.trim())) {
                    self.translate = [x, y];
                } else {
                    return Outcome::Value;
                }
            }
            "inset-inline-start" | "inset-inline-end" | "inset-block-start" | "inset-block-end" => {
                if let Some(offset) = u.dim(v) {
                    side(&mut s.inset, &k[6..], offset);
                } else {
                    return Outcome::Value;
                }
            }
            "inset-inline" | "inset-block" => {
                let mut values = components(v);
                let Some(first) = values.next() else {
                    return Outcome::Value;
                };
                if let (Some(a), Some(b)) = (u.dim(first), u.dim(values.next().unwrap_or(first))) {
                    if k == "inset-inline" {
                        s.inset.left = a;
                        s.inset.right = b;
                    } else {
                        s.inset.top = a;
                        s.inset.bottom = b;
                    }
                } else {
                    return Outcome::Value;
                }
            }
            "position" => {
                s.position = match v {
                    "absolute" => Position::Absolute,
                    "static" => Position::Static,
                    "relative" => Position::Relative,
                    _ => return Outcome::Value,
                };
                self.positioned = v != "static";
            }
            "z-index" => {
                if v == "auto" {
                    self.z_index = 0;
                } else if let Ok(index) = v.parse() {
                    self.z_index = index;
                } else {
                    return Outcome::Value;
                }
            }
            "inset" => {
                if let Some(inset) = edges(v, |x| u.dim(x)) {
                    s.inset = inset;
                } else {
                    return Outcome::Value;
                }
            }
            "left" | "right" | "top" | "bottom" => {
                if let Some(offset) = u.dim(v) {
                    side(&mut s.inset, k, offset);
                } else {
                    return Outcome::Value;
                }
            }
            "overflow" | "overflow-x" | "overflow-y" => {
                let clip = |v| match v {
                    "hidden" => Some(Overflow::Hidden),
                    "clip" => Some(Overflow::Clip),
                    // Keep content reachable by page scrolling until individual
                    // scroll containers have their own input and scroll state.
                    "visible" | "scroll" | "auto" => Some(Overflow::Visible),
                    _ => None,
                };
                if k == "overflow" {
                    let mut parts = v.split_ascii_whitespace();
                    if let Some(x) = parts.next()
                        && let Some((x, y)) = clip(x).zip(clip(parts.next().unwrap_or(x)))
                        && parts.next().is_none()
                    {
                        s.overflow.x = x;
                        s.overflow.y = y;
                    } else {
                        return Outcome::Value;
                    }
                } else if let Some(value) = clip(v) {
                    if k == "overflow-x" {
                        s.overflow.x = value;
                    } else {
                        s.overflow.y = value;
                    }
                } else {
                    return Outcome::Value;
                }
                if v.split_ascii_whitespace()
                    .any(|x| matches!(x, "scroll" | "auto"))
                {
                    return Outcome::Partial;
                }
            }
            "display" => {
                s.display = match v {
                    "none" => Display::None,
                    "flex" | "inline-flex" | "table-row" => Display::Flex,
                    "table-caption" | "table-cell" | "table-row-group" | "table-header-group"
                    | "table-footer-group" => Display::Block,
                    "grid" | "inline-grid" => Display::Grid,
                    "flow-root" => Display::FlowRoot,
                    "block" | "inline" | "inline-block" | "list-item" | "table" => Display::Block,
                    _ => return Outcome::Value,
                };
                self.table = match v {
                    "table" => TablePart::Table,
                    "table-caption" => TablePart::Caption,
                    "table-row-group" | "table-header-group" | "table-footer-group" => {
                        TablePart::Group
                    }
                    "table-row" => TablePart::Row,
                    "table-cell" => TablePart::Cell { cols: 1, rows: 1 },
                    _ => TablePart::None,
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
            "fill" => {
                f.svg_fill = match v {
                    "currentcolor" => Some(f.color),
                    "none" => Some([0; 4]),
                    _ => color(v),
                }
            }
            "color" => {
                if let Some(c) = color(v) {
                    f.color = c
                } else {
                    return Outcome::Value;
                }
            }
            "background" => {
                self.tile = Background::default();
                self.tile.parse(v, u);
                self.background = color(v).unwrap_or([0; 4]);
            }
            "object-fit" => {
                self.object_fit = match v {
                    "fill" => ObjectFit::Fill,
                    "contain" => ObjectFit::Contain,
                    "cover" => ObjectFit::Cover,
                    _ => return Outcome::Value,
                }
            }
            "background-image" => self.tile.dot = Background::circle(v, u),
            "background-size" => {
                let mut parts = components(v);
                self.tile.size =
                    std::array::from_fn(|_| parts.next().and_then(|n| u.px(n)).unwrap_or(0.));
            }
            "background-position" | "background-repeat" => self.tile.parse(v, u),
            "background-color" => {
                if let Some(c) = color(v) {
                    self.background = c
                } else {
                    return Outcome::Value;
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
                } else {
                    return Outcome::Value;
                }
            }
            "font-weight" => {
                f.weight = match v {
                    "bold" | "bolder" => Weight::BOLD,
                    "normal" => Weight::NORMAL,
                    _ => match v.parse() {
                        Ok(n) => Weight(n),
                        Err(_) => return Outcome::Value,
                    },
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
                if let Some(n) = number(v) {
                    f.leading = n.clamp(0.25, 10.);
                    f.fixed_line_height = None;
                } else if let Some(n) = u.resolve(v) {
                    f.leading = (n / u.em).clamp(0.25, 10.);
                    f.fixed_line_height = Some(f.leading * u.em);
                } else if v == "normal" {
                    f.leading = 1.3;
                    f.fixed_line_height = None;
                } else {
                    return Outcome::Value;
                }
            }
            "white-space" => {
                if !matches!(
                    v,
                    "normal" | "nowrap" | "pre" | "pre-line" | "pre-wrap" | "break-spaces"
                ) {
                    return Outcome::Value;
                }
                f.pre = matches!(v, "pre" | "pre-wrap" | "break-spaces");
                f.pre_line = v == "pre-line";
                f.nowrap = matches!(v, "pre" | "nowrap");
            }
            "overflow-wrap" | "word-wrap" => match v {
                "anywhere" | "break-word" => f.break_word = true,
                "normal" => f.break_word = false,
                _ => return Outcome::Value,
            },
            "word-spacing" => {
                if v == "normal" {
                    f.word_spacing = 0.;
                } else if let Some(px) = u.px(v)
                    && number(v).is_none_or(|n| n == 0.)
                {
                    f.word_spacing = px;
                } else {
                    return Outcome::Value;
                }
            }
            "word-break" => match v {
                "break-all" => f.break_all = true,
                "normal" => f.break_all = false,
                _ => return Outcome::Value,
            },
            "vertical-align" => {
                self.vertical_align = match v {
                    "top" | "text-top" => Some(AlignSelf::START),
                    "middle" => Some(AlignSelf::CENTER),
                    "bottom" | "text-bottom" => Some(AlignSelf::END),
                    _ => None,
                }
            }
            "list-style" | "list-style-type" => {
                f.markers = !v.split_whitespace().any(|s| s == "none")
            }
            "visibility" => self.invisible = matches!(v, "hidden" | "collapse"),
            "clip" => {
                self.clipped = v.starts_with("rect(")
                    && v.chars().filter(char::is_ascii_digit).all(|ch| ch == '0');
                if !self.clipped && v != "auto" {
                    return Outcome::Value;
                }
            }
            "clip-path" => {
                self.clipped = v == "inset(50%)";
                if !self.clipped && v != "none" {
                    return Outcome::Value;
                }
            }
            "margin-inline" | "margin-block" => {
                if let Some(r) = edges(v, |x| u.dim(x)) {
                    if k == "margin-inline" {
                        s.margin.left = r.top;
                        s.margin.right = r.right;
                    } else {
                        s.margin.top = r.top;
                        s.margin.bottom = r.right;
                    }
                } else {
                    return Outcome::Value;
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
                } else {
                    return Outcome::Value;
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
                } else {
                    return Outcome::Value;
                }
            }
            "padding" => {
                if let Some(r) = edges(v, |x| u.len(x)) {
                    s.padding = r
                } else {
                    return Outcome::Value;
                }
            }
            "border-width" => {
                if let Some(r) = edges(v, |x| u.len(x)) {
                    s.border = r
                } else {
                    return Outcome::Value;
                }
            }
            "border-color" => self.border_color = color(v),
            "border-radius" => {
                if let Some(r) = u.resolve(v) {
                    self.radius = r.max(0.)
                } else {
                    return Outcome::Value;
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
                } else if self.shrink {
                    return Outcome::Partial;
                } else {
                    return Outcome::Value;
                }
            }
            "height" | "block-size" => {
                if let Some(d) = u.dim(v) {
                    s.size.height = d
                } else {
                    return Outcome::Value;
                }
            }
            "max-width" | "max-inline-size" => {
                if v == "none" {
                    s.max_size.width = auto();
                } else if let Some(d) = u.dim(v) {
                    s.max_size.width = d
                } else {
                    return Outcome::Value;
                }
            }
            "max-height" | "max-block-size" => {
                if let Some(d) = u.dim(v) {
                    s.max_size.height = d
                } else {
                    return Outcome::Value;
                }
            }
            "min-width" | "min-inline-size" => {
                if let Some(d) = u.dim(v) {
                    s.min_size.width = d
                } else {
                    return Outcome::Value;
                }
            }
            "min-height" | "min-block-size" => {
                if let Some(d) = u.dim(v) {
                    s.min_size.height = d
                } else {
                    return Outcome::Value;
                }
            }
            "gap" | "grid-gap" => {
                let mut parts = components(v);
                if let Some(row) = parts.next().and_then(|n| u.len(n))
                    && let Some(col) = parts.next().map_or(Some(row), |n| u.len(n))
                    && parts.next().is_none()
                {
                    s.gap = Size {
                        width: col,
                        height: row,
                    };
                } else {
                    return Outcome::Value;
                }
            }
            "column-gap" | "grid-column-gap" => {
                if let Some(value) = u.len(v) {
                    s.gap.width = value
                } else {
                    return Outcome::Value;
                }
            }
            "row-gap" | "grid-row-gap" => {
                if let Some(value) = u.len(v) {
                    s.gap.height = value
                } else {
                    return Outcome::Value;
                }
            }
            "aspect-ratio" => {
                let pair = v.split_once('/').unwrap_or((v, "1"));
                if let (Some(w), Some(h)) = (number(pair.0.trim()), number(pair.1.trim()))
                    && w > 0.
                    && h > 0.
                    && (w / h).is_finite()
                {
                    s.aspect_ratio = Some(w / h);
                } else {
                    return Outcome::Value;
                }
            }
            "flex-flow" => {
                for part in v.split_whitespace() {
                    if matches!(part, "nowrap" | "wrap" | "wrap-reverse") {
                        self.property("flex-wrap", part, u);
                    } else {
                        self.property("flex-direction", part, u);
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
                s.flex_wrap = match v {
                    "wrap" => FlexWrap::Wrap,
                    "nowrap" => FlexWrap::NoWrap,
                    "wrap-reverse" => FlexWrap::WrapReverse,
                    _ => return Outcome::Value,
                }
            }
            "flex" => {
                let parts = components(v).take(4).collect::<Vec<_>>();
                let (grow, shrink, basis) = match parts.as_slice() {
                    ["none"] => (0., 0., auto()),
                    ["initial"] => (0., 1., auto()),
                    [one] if number(one).is_none() => {
                        let Some(size) = u.dim(one) else {
                            return Outcome::Value;
                        };
                        (1., 1., size)
                    }
                    [a, rest @ ..] => {
                        let Some(grow) = number(a) else {
                            return Outcome::Value;
                        };
                        let (shrink, rest) = match rest.split_first() {
                            Some((second, rest)) if number(second).is_some() => {
                                (number(second).unwrap(), rest)
                            }
                            _ => (1., rest),
                        };
                        let basis = match rest {
                            [] => percent(0_f32),
                            [size] => {
                                let Some(size) = u.dim(size) else {
                                    return Outcome::Value;
                                };
                                size
                            }
                            _ => return Outcome::Value,
                        };
                        (grow, shrink, basis)
                    }
                    _ => return Outcome::Value,
                };
                if grow >= 0. && shrink >= 0. {
                    s.flex_grow = grow;
                    s.flex_shrink = shrink;
                    s.flex_basis = basis;
                }
            }
            "flex-grow" => {
                if let Some(n) = number(v).filter(|n| *n >= 0.) {
                    s.flex_grow = n
                } else {
                    return Outcome::Value;
                }
            }
            "flex-shrink" => {
                if let Some(n) = number(v) {
                    s.flex_shrink = n
                } else {
                    return Outcome::Value;
                }
            }
            "flex-basis" => {
                if let Some(n) = u.dim(v) {
                    s.flex_basis = n
                } else {
                    return Outcome::Value;
                }
            }
            "align-items" => {
                s.align_items = match v {
                    "center" => AlignItems::CENTER,
                    "start" | "flex-start" => AlignItems::START,
                    "end" | "flex-end" => AlignItems::END,
                    "stretch" => AlignItems::STRETCH,
                    _ => Default::default(),
                }
            }
            "justify-content" => {
                s.justify_content = match v {
                    "center" => JustifyContent::CENTER,
                    "end" | "flex-end" => JustifyContent::END,
                    "space-between" => JustifyContent::SPACE_BETWEEN,
                    "space-around" => JustifyContent::SPACE_AROUND,
                    "space-evenly" => JustifyContent::SPACE_EVENLY,
                    _ => Default::default(),
                }
            }
            "grid-template-columns" | "grid-template-rows" => {
                if !grid::template(s, k, v, u) {
                    return Outcome::Value;
                }
            }
            "grid-column" | "grid-row" | "grid-column-start" | "grid-column-end"
            | "grid-row-start" | "grid-row-end" => grid::place(s, k, v),
            "font-size" => {} // Handled before relative lengths.
            _ => {
                if let Some(key) = k.strip_prefix("margin-")
                    && let Some(value) = u.dim(v)
                {
                    side(&mut s.margin, key, value)
                } else if let Some(key) = k.strip_prefix("padding-")
                    && let Some(value) = u.len(v)
                {
                    side(&mut s.padding, key, value)
                } else if k.starts_with("margin-") || k.starts_with("padding-") {
                    return Outcome::Value;
                } else {
                    return Outcome::Property;
                }
            }
        }
        Outcome::Handled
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

pub(super) fn inline_property(
    text: &str,
    name: &str,
    edit: Option<(&str, &str)>,
) -> (String, Option<String>) {
    let mut list = declarations(&mut Parser::new(text));
    let name = if name.starts_with("--") {
        name.to_owned()
    } else {
        name.to_ascii_lowercase()
    };
    let previous = list
        .iter()
        .rev()
        .find(|d| d.name == name)
        .map_or_else(String::new, |d| d.value.clone());
    let Some((value, priority)) = edit else {
        return (previous, None);
    };
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        || (!priority.is_empty() && !priority.eq_ignore_ascii_case("important"))
    {
        return (previous, None);
    }
    list.retain(|d| d.name != name);
    if !value.is_empty() {
        let rule = format!("{name}: {value}");
        let mut parsed = declarations(&mut Parser::new(&rule));
        if parsed.len() != 1 {
            return (previous, None);
        }
        parsed[0].important = !priority.is_empty();
        list.extend(parsed);
    }
    let mut output = String::new();
    for d in list {
        output.push_str(&d.name);
        output.push_str(": ");
        output.push_str(&d.value);
        if d.important {
            output.push_str(" !important");
        }
        output.push(';');
    }
    (previous, Some(output))
}
