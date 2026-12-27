//! Title blocks of the project's own, as Revit's title block families with their labels: lines, solid fills and lettering in
//! paper millimetres, drawn in a sheet's bottom right corner inside its border in place of the built-in title box. Lettering
//! may hold fields, `{KEY}`, which a sheet fills in when it's drawn: a field of the project's (`scope: project`, one value for
//! every sheet, `Model::title_values`), a field of each sheet's (`scope: sheet`, `Sheet::fields`), or one of the automatic
//! ones ([`AUTO`]: the project's name, the sheet's name, number and scale, the date, the sheet's place among the sheets, its
//! revision). A title block is made by commands, or read from a DXF drawing of one ([`from_dxf`]). This module knows the
//! title block and how it fills in; `sheet.rs` draws it.

use std::collections::{BTreeMap, BTreeSet};

use bimcraft_i18n::msg;
use serde::{Deserialize, Serialize};

use crate::dxf::{self, Dxf, Horizontal, Shape, Vertical};
use crate::geom::P2;
use crate::ids::Guid;
use crate::language::Language;
use crate::library::Kind;
use crate::model::{Element, Key, Model};
use crate::pen::{MAX_PEN, Pen};
use crate::prim::Rgb;

/// The widest and tallest a title block may be, mm: an A0's long side.
pub const MAX_SIZE: f64 = 1189.0;
/// The most lines, fills and texts one title block may hold, together.
pub const MAX_ITEMS: usize = 20_000;
/// The most points one line or fill of it may have.
pub const MAX_POINTS: usize = 10_000;
/// The most fields one title block may define.
pub const MAX_FIELDS: usize = 200;
/// The longest a field's key may be.
pub const MAX_KEY: usize = 40;
/// The longest a text or a field's value may be.
pub const MAX_TEXT: usize = 1024;
/// The smallest and largest lettering, mm on paper.
pub const MIN_LETTERING: f64 = 0.5;
pub const MAX_LETTERING: f64 = 100.0;

/// What a sheet's `title_block` says to be drawn with no title block at all: no border, title box or folding marks, for one
/// drawn on the sheet itself. No title block of the project's may take the name.
pub const NONE: &str = "none";

/// Whether `name` is [`NONE`], in any case and with spaces round it, as `sheet` and `modify` take it.
pub fn means_none(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case(NONE)
}

/// The fields every title block has without defining them, each with what it gives, as `title_block` lists them.
pub const AUTO: &[(&str, &str)] = &[
    ("PROJECT", "the project's name"),
    ("SHEET_NAME", "the sheet's name"),
    ("SHEET_NUMBER", "the sheet's number"),
    ("SCALE", "the scale of the views on it (1 : 100), or AS INDICATED when they differ"),
    ("DATE", "today's date, as the project's language writes dates"),
    ("SHEET_INDEX", "the sheet's place among the project's sheets, by number, from 1 (two digits)"),
    ("SHEET_COUNT", "how many sheets the project has (two digits)"),
    ("REVISION", "the latest revision of the revision clouds on the sheet and on the views placed on it"),
    // The project's information (`project_info`, `crate::project_info::TITLE_KEYS`).
    ("CLIENT", "the project information's client"),
    ("PROJECT_NUMBER", "the project information's number"),
    ("PROJECT_ADDRESS", "the project information's address"),
    ("PROJECT_STATUS", "the project information's status"),
    ("ISSUE_DATE", "the project information's issue date"),
    ("AUTHOR", "the project information's author"),
    ("ORGANIZATION", "the project information's organization name"),
    ("ORGANIZATION_DESCRIPTION", "the project information's organization description"),
    ("BUILDING", "the project information's building name"),
];

/// Whose a field is: the project's, one value for every sheet, or each sheet's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    #[default]
    Sheet,
    Project,
}

/// Which way a text runs from its point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// A field the user fills in: its key, as the lettering names it (`{CLIENT}`), its label, as the desktop shows it, whose it
/// is, and what it says until it's given a value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub key: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default)]
    pub scope: Scope,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub default: String,
}

impl Field {
    /// Its label, else its key.
    pub fn shown(&self) -> &str {
        if self.label.trim().is_empty() { &self.key } else { &self.label }
    }
}

/// A line of it: points in mm from the title block's bottom left corner, closed or not, in a pen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    pub points: Vec<P2>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    #[serde(default = "fine")]
    pub pen: Pen,
    /// Its colour, `[r, g, b]`; none, the drawing's ink.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}

fn fine() -> Pen {
    Pen::FINE
}

/// A filled area of it: rings in mm from its bottom left corner, filled through (a logo's).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fill {
    pub rings: Vec<Vec<P2>>,
    /// Its colour, `[r, g, b]`; none, the drawing's ink.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}

/// A line of lettering: where it starts (or is centred, or ends), mm from its bottom left corner, on its baseline; its
/// capitals' height, mm; its angle, degrees counter-clockwise; and its text, which may name fields as `{KEY}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub at: P2,
    pub text: String,
    #[serde(default = "lettering")]
    pub size: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: f64,
    #[serde(default)]
    pub align: Align,
    /// Its colour, `[r, g, b]`; none, the drawing's ink.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// How much wider than its font draws it.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub width_factor: f64,
}

fn one() -> f64 {
    1.0
}

fn is_one(x: &f64) -> bool {
    *x == 1.0
}

fn arial() -> String {
    crate::text::ARIAL.into()
}

fn lettering() -> f64 {
    2.5
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

/// A title block: its box, `width` by `height` mm, which stands in the sheet's bottom right corner inside its border, and
/// what it draws there; and the fields its lettering fills in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TitleBlock {
    pub width: f64,
    pub height: f64,
    /// The font its lettering is in, as a text type names one: a font the system has (one it hasn't is stood in for).
    #[serde(default = "arial")]
    pub font: String,
    /// Opposite corners in millimetres from the bottom left of the paper, for automatic placement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawing_area: Option<[P2; 2]>,
    /// The family's linework supplies the outer frame. Standard fold marks remain independent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub template_border: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Stroke>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fills: Vec<Fill>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<Text>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
}

impl Default for TitleBlock {
    /// The starter: the built-in title box's size (NBR 16752's 178 mm wide), its outline and a rule, and the sheet's name,
    /// number and scale, and the project's.
    fn default() -> TitleBlock {
        let (w, h) = (178.0, 40.0);
        TitleBlock {
            width: w,
            height: h,
            font: arial(),
            drawing_area: None,
            template_border: false,
            lines: vec![
                Stroke { points: vec![P2(0.0, 0.0), P2(w, 0.0), P2(w, h), P2(0.0, h)], closed: true, pen: Pen::BORDER, color: None },
                Stroke { points: vec![P2(0.0, 26.0), P2(w, 26.0)], closed: false, pen: Pen::PROJECTION, color: None },
                Stroke { points: vec![P2(w - 50.0, 0.0), P2(w - 50.0, 26.0)], closed: false, pen: Pen::PROJECTION, color: None },
            ],
            fills: Vec::new(),
            texts: vec![
                Text {
                    at: P2(4.0, 30.5),
                    text: "{PROJECT}".into(),
                    size: 5.0,
                    angle: 0.0,
                    align: Align::Left,
                    color: None,
                    width_factor: 1.0,
                },
                Text {
                    at: P2(4.0, 15.25),
                    text: "{SHEET_NAME}".into(),
                    size: 3.5,
                    angle: 0.0,
                    align: Align::Left,
                    color: None,
                    width_factor: 1.0,
                },
                Text {
                    at: P2(4.0, 6.0),
                    text: "{SCALE}".into(),
                    size: 2.0,
                    angle: 0.0,
                    align: Align::Left,
                    color: None,
                    width_factor: 1.0,
                },
                Text {
                    at: P2(w - 25.0, 9.5),
                    text: "{SHEET_NUMBER}".into(),
                    size: 7.0,
                    angle: 0.0,
                    align: Align::Center,
                    color: None,
                    width_factor: 1.0,
                },
            ],
            fields: Vec::new(),
        }
    }
}

/// Whether `key` may name a field: letters, digits and `_`, starting with a letter, up to [`MAX_KEY`].
pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_KEY
        && key.starts_with(|c: char| c.is_ascii_alphabetic())
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `key` is one of the automatic fields.
pub fn is_auto(key: &str) -> bool {
    AUTO.iter().any(|(k, _)| k.eq_ignore_ascii_case(key))
}

/// The keys `text` names, `{KEY}`, in the order it names them, uppercase.
pub fn keys_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) if valid_key(&after[..close]) => {
                out.push(after[..close].to_ascii_uppercase());
                rest = &after[close + 1..];
            }
            _ => rest = after,
        }
    }
    out
}

/// `text` with each `{KEY}` that `values` has (by its uppercase key) put in its place; a key it hasn't stays as written.
pub fn fill(text: &str, values: &BTreeMap<String, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}') {
            Some(close) if valid_key(&after[..close]) => {
                let key = &after[..close];
                match values.get(&key.to_ascii_uppercase()) {
                    Some(v) => out.push_str(v),
                    None => {
                        out.push('{');
                        out.push_str(key);
                        out.push('}');
                    }
                }
                rest = &after[close + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

impl TitleBlock {
    /// The fields its lettering names that it doesn't define and that aren't automatic, uppercase.
    pub fn undefined(&self) -> BTreeSet<String> {
        let defined: BTreeSet<String> = self.fields.iter().map(|f| f.key.to_ascii_uppercase()).collect();
        self.texts.iter().flat_map(|t| keys_in(&t.text)).filter(|k| !is_auto(k) && !defined.contains(k)).collect()
    }

    /// The field of `key`, by its uppercase key.
    pub fn field(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.key.eq_ignore_ascii_case(key))
    }

    /// Why it isn't one `name` may be, if it isn't.
    pub fn check(&self, name: &str) -> Result<(), String> {
        let who = format!("title block `{name}`");
        if means_none(name) {
            return Err(format!("{who}: `{NONE}` is what a sheet names to have no title block; call it something else"));
        }
        let size = |what: &str, x: f64| {
            if x.is_finite() && x > 0.0 && x <= MAX_SIZE {
                Ok(())
            } else {
                Err(format!("{who}: its {what} is {x} mm; it's more than 0, up to {MAX_SIZE}"))
            }
        };
        size("width", self.width)?;
        size("height", self.height)?;
        let n = self.font.trim().chars().count();
        if n == 0 || n > crate::model::MAX_TEXT || self.font.chars().any(char::is_control) {
            return Err(format!("{who}: a font is named by up to {} characters", crate::model::MAX_TEXT));
        }
        let paper = crate::model::MAX_PAPER;
        if let Some([lo, hi]) = self.drawing_area
            && !(lo.0 >= 0.0 && lo.1 >= 0.0 && hi.0 <= paper && hi.1 <= paper && lo.0 < hi.0 && lo.1 < hi.1)
        {
            return Err(format!("{who}: drawing_area needs ordered bottom-left and top-right paper coordinates in mm, from 0 to {paper}"));
        }
        let items = self.lines.len() + self.fills.len() + self.texts.len();
        if items > MAX_ITEMS {
            return Err(format!("{who}: it holds {items} lines, fills and texts; up to {MAX_ITEMS}"));
        }
        // A point may stand a little past its box (a logo's edge), not anywhere at all.
        let near = |p: &P2| p.0.is_finite() && p.1.is_finite() && p.0.abs() <= 2.0 * MAX_SIZE && p.1.abs() <= 2.0 * MAX_SIZE;
        for (i, l) in self.lines.iter().enumerate() {
            if l.points.len() < 2 || l.points.len() > MAX_POINTS {
                return Err(format!("{who}: line {i} has {} points; it has 2 to {MAX_POINTS}", l.points.len()));
            }
            if !l.points.iter().all(near) {
                return Err(format!("{who}: line {i} has a point that isn't a number, or lies far past the title block"));
            }
            if l.pen.0 > MAX_PEN {
                return Err(format!("{who}: line {i} is in pen {}; pens are 0 to {MAX_PEN}", l.pen.0));
            }
        }
        for (i, f) in self.fills.iter().enumerate() {
            if f.rings.is_empty() || f.rings.iter().any(|r| r.len() < 3 || r.len() > MAX_POINTS) {
                return Err(format!("{who}: fill {i} needs rings of 3 to {MAX_POINTS} points"));
            }
            if !f.rings.iter().flatten().all(near) {
                return Err(format!("{who}: fill {i} has a point that isn't a number, or lies far past the title block"));
            }
        }
        for (i, t) in self.texts.iter().enumerate() {
            if !near(&t.at) {
                return Err(format!("{who}: text {i} stands at a point that isn't a number, or lies far past the title block"));
            }
            if !(MIN_LETTERING..=MAX_LETTERING).contains(&t.size) {
                return Err(format!("{who}: text {i} is {} mm tall; lettering is {MIN_LETTERING} to {MAX_LETTERING} mm", t.size));
            }
            if !t.angle.is_finite() {
                return Err(format!("{who}: text {i}'s angle isn't a number"));
            }
            if !(0.1..=10.0).contains(&t.width_factor) {
                return Err(format!("{who}: text {i}'s width factor, {}, isn't from 0.1 to 10", t.width_factor));
            }
            if t.text.chars().count() > MAX_TEXT || t.text.contains(['\n', '\r']) {
                return Err(format!("{who}: text {i} is one line of up to {MAX_TEXT} characters"));
            }
        }
        if self.fields.len() > MAX_FIELDS {
            return Err(format!("{who}: it defines {} fields; up to {MAX_FIELDS}", self.fields.len()));
        }
        let mut seen = BTreeSet::new();
        for f in &self.fields {
            if !valid_key(&f.key) {
                return Err(format!(
                    "{who}: field `{}` isn't a key: letters, digits and `_`, starting with a letter, up to {MAX_KEY}",
                    f.key
                ));
            }
            if is_auto(&f.key) {
                return Err(format!("{who}: `{}` is an automatic field; it needn't be defined", f.key));
            }
            if !seen.insert(f.key.to_ascii_uppercase()) {
                return Err(format!("{who}: field `{}` is defined twice", f.key));
            }
            if f.label.chars().count() > crate::model::MAX_TEXT || f.default.chars().count() > MAX_TEXT {
                return Err(format!("{who}: field `{}`'s label or default is too long", f.key));
            }
        }
        Ok(())
    }

    /// Its lines, fills and texts moved by `by`, mm.
    fn moved(&mut self, by: P2) {
        self.lines.iter_mut().flat_map(|l| l.points.iter_mut()).for_each(|p| *p = *p + by);
        self.fills.iter_mut().flat_map(|f| f.rings.iter_mut().flatten()).for_each(|p| *p = *p + by);
        self.texts.iter_mut().for_each(|t| t.at = t.at + by);
    }
}

impl Text {
    /// It laid out in `font` as it letters `shown` (its text with its fields filled in): one line, mm, y down from its top left.
    pub fn layout(&self, font: &str, shown: &str) -> crate::text::Layout {
        let t = crate::text::TextType {
            font: font.to_string(),
            size: self.size,
            width_factor: self.width_factor,
            ..crate::text::TextType::default()
        };
        crate::text::layout(&t, shown, &crate::text::styles(&t, shown, false, &[]))
    }

    /// The box round it as it letters `shown` in `font`, mm from the title block's corner: its four corners, from the start of
    /// its baseline (a little under it) round counter-clockwise, turned with it.
    pub fn outline(&self, font: &str, shown: &str) -> [P2; 4] {
        let w = self.layout(font, shown).width.max(self.size);
        let start = match self.align {
            Align::Left => 0.0,
            Align::Center => -w / 2.0,
            Align::Right => -w,
        };
        let (s, c) = self.angle.to_radians().sin_cos();
        let along = |d: f64| P2(d * c, d * s);
        let up = |d: f64| P2(-d * s, d * c);
        let a = self.at + along(start) + up(-0.25 * self.size);
        let tall = 1.5 * self.size;
        [a, a + along(w), a + along(w) + up(tall), a + up(tall)]
    }
}

/// A key for a field made of a text that says `text`: its letters and digits in capitals, accents taken off, the rest `_`, up
/// to [`MAX_KEY`]; `FIELD` when that leaves none.
pub fn key_for(text: &str) -> String {
    let plain = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'A',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'O',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
        'ç' | 'Ç' => 'C',
        'ñ' | 'Ñ' => 'N',
        c if c.is_ascii_alphanumeric() => c.to_ascii_uppercase(),
        _ => '_',
    };
    let mut key = String::new();
    for c in text.chars().map(plain) {
        if !(c == '_' && (key.is_empty() || key.ends_with('_'))) {
            key.push(c);
        }
    }
    let key: String = key.trim_matches('_').chars().skip_while(|c| !c.is_ascii_alphabetic()).take(MAX_KEY).collect();
    let key = key.trim_end_matches('_').to_string();
    if valid_key(&key) && !is_auto(&key) { key } else { "FIELD".into() }
}

impl TitleBlock {
    /// Text `i` made a field: it letters `{KEY}`, and field `key` (the project's or each sheet's, as `scope` says) says what the
    /// text said until it's given a value. Why not, when it can't be: no text `i`, a key that isn't one or is automatic, or one
    /// another field has.
    pub fn make_field(&mut self, i: usize, key: &str, scope: Scope) -> Result<(), String> {
        let key = key.trim().to_ascii_uppercase();
        if !valid_key(&key) {
            return Err(format!("`{key}` isn't a key: letters, digits and `_`, starting with a letter, up to {MAX_KEY}"));
        }
        if is_auto(&key) {
            return Err(format!("`{key}` is an automatic field"));
        }
        if self.field(&key).is_some() {
            return Err(format!("there's already a field `{key}`"));
        }
        let t = self.texts.get_mut(i).ok_or_else(|| format!("there's no text {i}"))?;
        let default = std::mem::replace(&mut t.text, format!("{{{key}}}"));
        self.fields.push(Field { key, label: String::new(), scope, default });
        Ok(())
    }
}

/// The key of a text that is one field and nothing else, `{KEY}`, uppercase; none, any other text.
pub fn whole_key(text: &str) -> Option<String> {
    let inner = text.trim().strip_prefix('{')?.strip_suffix('}')?;
    let key = inner.trim().to_ascii_uppercase();
    (!inner.contains(['{', '}']) && valid_key(&key)).then_some(key)
}

impl TitleBlock {
    /// A key for a field made of a text saying `text`: [`key_for`] it, numbered (`_2`, `_3`…) past the fields it has.
    pub fn free_key(&self, text: &str) -> String {
        let base = key_for(text);
        if self.field(&base).is_none() {
            return base;
        }
        (2..=MAX_FIELDS + 1)
            .map(|n| {
                let tail = format!("_{n}");
                let head: String = base.chars().take(MAX_KEY - tail.len()).collect();
                format!("{}{tail}", head.trim_end_matches('_'))
            })
            .find(|k| self.field(k).is_none())
            .unwrap_or(base)
    }

    /// Text `i`, a field alone, made the text it says until it's given a value (its field's default) again; the field goes
    /// when no other text names it. Why not, when it can't be: no text `i`, or one that isn't a field of its own.
    pub fn make_text(&mut self, i: usize) -> Result<(), String> {
        let t = self.texts.get(i).ok_or_else(|| format!("there's no text {i}"))?;
        let key =
            whole_key(&t.text).filter(|k| self.field(k).is_some()).ok_or_else(|| format!("text {i} isn't a field of this title block"))?;
        let default = self.field(&key).map(|f| f.default.clone()).unwrap_or_default();
        if let Some(t) = self.texts.get_mut(i) {
            t.text = default;
        }
        if !self.texts.iter().any(|t| keys_in(&t.text).iter().any(|k| k.eq_ignore_ascii_case(&key))) {
            self.fields.retain(|f| !f.key.eq_ignore_ascii_case(&key));
        }
        Ok(())
    }
}

/// Why `values`, fields' values by key, aren't (`who`'s, as the error names them), if they aren't: each key a key, uppercase,
/// each value one line of up to [`MAX_TEXT`] characters, up to [`MAX_FIELDS`] of them.
pub fn check_values(who: &str, values: &BTreeMap<String, String>) -> Result<(), String> {
    if values.len() > MAX_FIELDS {
        return Err(format!("{who}: {} values; up to {MAX_FIELDS}", values.len()));
    }
    for (k, v) in values {
        if !valid_key(k) || k.to_ascii_uppercase() != *k {
            return Err(format!("{who}: `{k}` isn't a field's key: capitals, digits and `_`, starting with a letter, up to {MAX_KEY}"));
        }
        if v.chars().count() > MAX_TEXT || v.contains(['\n', '\r']) {
            return Err(format!("{who}: `{k}` is one line of up to {MAX_TEXT} characters"));
        }
    }
    Ok(())
}

/// Today's date, as `language` writes dates: day, month and year, ISO's year, month and day in English and Swedish.
pub fn today(language: Language) -> String {
    #[cfg(not(target_arch = "wasm32"))]
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400);
    // The browser has no system clock in Rust's std (it would panic there): JavaScript's, in ms since the epoch.
    #[cfg(target_arch = "wasm32")]
    let days = (js_sys::Date::now() / 86_400_000.0).max(0.0) as u64;
    let (y, m, d) = civil(i64::try_from(days).unwrap_or(0));
    date(language, y, m, d)
}

/// Year, month and day as `language` writes them.
pub fn date(language: Language, y: i64, m: u32, d: u32) -> String {
    match language {
        Language::English | Language::Swedish => format!("{y:04}-{m:02}-{d:02}"),
        Language::German | Language::Czech => format!("{d:02}.{m:02}.{y:04}"),
        Language::Dutch => format!("{d:02}-{m:02}-{y:04}"),
        _ => format!("{d:02}/{m:02}/{y:04}"),
    }
}

/// The year, month and day `days` days after 1 January 1970 (Howard Hinnant's civil-from-days).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// The latest of `revisions`: the longest, then the last in order, so `Rev 10` comes after `Rev 9` and `C` after `B`.
fn latest<'a>(revisions: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    revisions.filter(|r| !r.trim().is_empty()).max_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)))
}

/// What every field of sheet `id`'s title block says, by uppercase key: the automatic ones (`scale` is its views' scale),
/// then each field's default, the project's value of a project field and the sheet's of a
/// sheet field over it. A sheet's or the project's value of an automatic field (`DATE`, say) is given over the automatic one.
pub fn values(m: &Model, id: impl Key, scale: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(sheet) = m.sheet(id) else { return out };
    let guid = m.guid(id);
    let mut numbers: Vec<&str> =
        m.elements.values().filter_map(|e| if let Element::Sheet(s) = e { Some(s.number.as_str()) } else { None }).collect();
    numbers.sort_by(|a, b| natural(a, b));
    let index = numbers.iter().position(|n| *n == sheet.number).map_or(0, |i| i + 1);
    // Its views', and its own: the clouds on it and on what it shows.
    let views: BTreeSet<crate::ids::Guid> = m
        .on_sheet(id)
        .into_iter()
        .filter_map(|v| match m.elements.get(v) {
            Some(Element::Viewport(vp)) => Some(vp.view),
            _ => None,
        })
        .chain(std::iter::once(guid))
        .collect();
    let revision = latest(m.elements.values().filter_map(|e| match e {
        Element::DetailLine(l) if l.cloud.is_some() && views.contains(&l.view) => l.revision.as_deref(),
        _ => None,
    }));
    for (k, v) in [
        ("PROJECT", m.name.clone()),
        ("SHEET_NAME", sheet.name.clone()),
        ("SHEET_NUMBER", sheet.number.clone()),
        ("SCALE", scale.to_string()),
        ("DATE", today(m.language)),
        ("SHEET_INDEX", format!("{index:02}")),
        ("SHEET_COUNT", format!("{:02}", numbers.len())),
        ("REVISION", revision.unwrap_or_default().to_string()),
    ] {
        out.insert(k.to_string(), v);
    }
    out.extend(m.info_title_values());
    let tb = m.title_blocks.get(&sheet.title_block);
    for f in tb.iter().flat_map(|t| t.fields.iter()) {
        let key = f.key.to_ascii_uppercase();
        let given = match f.scope {
            Scope::Project => m.title_values.get(&key),
            Scope::Sheet => sheet.fields.get(&key),
        };
        out.insert(key, given.filter(|v| !v.is_empty()).unwrap_or(&f.default).clone());
    }
    // An automatic field given a value, the project's or the sheet's (a date to issue on), says that.
    for (k, _) in AUTO {
        if let Some(v) = sheet.fields.get(*k).or_else(|| m.title_values.get(*k)).filter(|v| !v.is_empty()) {
            out.insert((*k).to_string(), v.clone());
        }
    }
    out
}

impl Model {
    /// A project from before its information was an element had what it says (its client, its number, `project_info::TITLE_KEYS`)
    /// in the title values, and in title blocks' own fields, which every title block has now. The values go onto the
    /// information, with a project field's default where nothing was said; the fields go. A sheet that lettered something else
    /// than the information says now (a sheet field's default, a second title block's) holds it as its own value, so each sheet
    /// letters what it did. It runs on a file as it is read, whose sheets still name their title blocks by GUID.
    pub fn information_from_title_blocks(&mut self) {
        use crate::project_info::field_of_key;
        let keys: Vec<String> = self.title_values.keys().filter(|k| field_of_key(k).is_some()).cloned().collect();
        let mut said: BTreeMap<String, String> = BTreeMap::new();
        for key in keys {
            if let Some(v) = self.title_values.remove(&key).filter(|v| !v.is_empty()) {
                // Spaces alone are a blank that was meant: they go on no information, and no default stands in for them.
                if !v.trim().is_empty() {
                    self.inform(&key, &v);
                }
                said.insert(key, v);
            }
        }
        // Each title block's fields of such a key, taken out of it.
        let mut gone: Vec<(String, Field)> = Vec::new();
        for (name, tb) in &mut self.title_blocks {
            tb.fields.retain(|f| {
                if field_of_key(&f.key).is_none() {
                    return true;
                }
                // A sheet's value is one line, as the information is.
                let default = f.default.split(['\r', '\n']).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
                gone.push((name.clone(), Field { key: f.key.to_ascii_uppercase(), default, ..f.clone() }));
                false
            });
        }
        if gone.is_empty() {
            return;
        }
        for (_, f) in gone.iter().filter(|(_, f)| f.scope == Scope::Project && !f.default.trim().is_empty()) {
            if !said.contains_key(&f.key) && self.info_title_values().get(&f.key).is_none_or(String::is_empty) {
                self.inform(&f.key, &f.default);
            }
        }
        let now = self.info_title_values();
        let library = &self.library;
        let named = |text: &str| {
            let entry = Guid::parse(text).filter(|g| g.pending().is_none()).and_then(|g| library.by_guid(g));
            entry.filter(|(_, e)| e.kind == Kind::TitleBlock).map_or_else(|| text.to_string(), |(_, e)| e.name.clone())
        };
        for e in self.elements.values_mut() {
            let Element::Sheet(sheet) = e else { continue };
            let title_block = named(&sheet.title_block);
            for (_, f) in gone.iter().filter(|(name, _)| *name == title_block) {
                let lettered = match f.scope {
                    Scope::Project => {
                        // A sheet's own value of a project field was never lettered.
                        sheet.fields.remove(&f.key);
                        said.get(&f.key).unwrap_or(&f.default)
                    }
                    Scope::Sheet => sheet.fields.get(&f.key).filter(|v| !v.is_empty()).unwrap_or(&f.default),
                };
                let kept = f.scope == Scope::Sheet || now.get(&f.key).is_none_or(|n| n.trim() != lettered.trim());
                if kept && !lettered.is_empty() && sheet.fields.len() < MAX_FIELDS {
                    let lettered = lettered.clone();
                    sheet.fields.insert(f.key.clone(), lettered);
                }
            }
        }
    }

    /// What the sheets of a file of ours each held of the project (its client, its number, `project_info::TITLE_KEYS`), when a
    /// title block had no other place for it, put on the project's information and taken off the sheets, so that who corrects it
    /// there corrects every sheet: a value that every sheet with one says alike, where the information says nothing or the same.
    /// A drawing never gets new words from the conversion, so where a sheet that said nothing would letter it now, each keeps its own.
    pub(crate) fn information_from_sheets(&mut self) {
        for (field, key) in crate::project_info::TITLE_KEYS {
            let mut info = self.project_info().map(|(_, i)| i.clone()).unwrap_or_default();
            let sheets = || self.elements.values().filter_map(|e| if let Element::Sheet(s) = e { Some(s) } else { None });
            let said: BTreeSet<String> =
                sheets().filter_map(|s| s.fields.get(key).map(|v| v.trim().to_string())).filter(|v| !v.is_empty()).collect();
            let mut said = said.into_iter();
            let (Some(value), None) = (said.next(), said.next()) else { continue };
            let Some(now) = info.get_mut(field) else { continue };
            if now.trim().is_empty() {
                now.clone_from(&value);
                if info.check("the project's information").is_err() || sheets().any(|s| self.letters_information(s, key)) {
                    continue;
                }
                self.set_info(field, value);
            } else if now.trim() != value {
                continue;
            }
            for e in self.elements.values_mut() {
                // Spaces alone are a blank that was meant, and stay.
                if let Element::Sheet(s) = e
                    && s.fields.get(key).is_some_and(|v| v.is_empty() || !v.trim().is_empty())
                {
                    s.fields.remove(key);
                }
            }
        }
    }

    /// Whether `sheet` letters what the project's information says under `key`, and not a value of its own.
    fn letters_information(&self, sheet: &crate::model::Sheet, key: &str) -> bool {
        // What the built-in title box says of the information, whatever the sheet holds (`render`'s `sheet.rs`).
        const BOX: [&str; 4] = ["CLIENT", "PROJECT_NUMBER", "PROJECT_STATUS", "ISSUE_DATE"];
        match self.title_blocks.get(&sheet.title_block) {
            _ if sheet.has_no_title_block() => false,
            Some(tb) => {
                sheet.fields.get(key).is_none_or(String::is_empty) && tb.texts.iter().any(|t| keys_in(&t.text).iter().any(|k| k == key))
            }
            None => BOX.contains(&key),
        }
    }

    /// Field `f` of a title block, one of the project's information whose value is the project's, given to an open project: its
    /// default is what the information says where it says nothing yet. No sheet is touched, as each letters the information.
    pub fn inform_by_default(&mut self, f: &Field) {
        let default = f.default.split(['\r', '\n']).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
        if !default.trim().is_empty() && self.info_title_values().get(&f.key).is_none_or(String::is_empty) {
            self.inform(&f.key, &default);
        }
    }

    /// The project's information's field of title-block key `key` set to `value`, as much of it as the field holds.
    fn inform(&mut self, key: &str, value: &str) {
        let Some(field) = crate::project_info::field_of_key(key) else { return };
        let most = if field == "address" { crate::project_info::MAX_ADDRESS } else { crate::model::MAX_TEXT };
        self.set_info(field, value.chars().take(most).collect());
    }
}

/// Sheet numbers in the order people read them: `A2` before `A10`.
fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let split = |s: &str| {
        let digits = s.trim_end_matches(|c: char| !c.is_ascii_digit());
        let start = digits.rfind(|c: char| !c.is_ascii_digit()).map_or(0, |i| i + 1);
        (s[..start].to_string(), digits[start..].parse::<u64>().unwrap_or(0), s.to_string())
    };
    split(a).cmp(&split(b))
}

/// What each field of sheet `id`'s title block says, by key: [`values`], its scale as its title box gives it.
pub fn sheet_values(m: &Model, id: impl crate::model::Key) -> BTreeMap<String, String> {
    let guid = m.guid(id);
    let scaled: Vec<&crate::model::Viewport> = m
        .on_sheet(id)
        .into_iter()
        .filter_map(|v| match m.elements.get(v) {
            Some(Element::Viewport(vp)) if vp.sheet == guid && !matches!(m.elements.get(vp.view), Some(Element::Schedule(_))) => Some(vp),
            _ => None,
        })
        .collect();
    values(m, id, &scale_value(&scaled, m.language, m.units))
}

/// The scale a title block's `{SCALE}` gives: its views' (`1 : 100`), when they share one, else "AS INDICATED", in `language`.
#[doc(hidden)]
pub fn scale_value(views: &[&crate::model::Viewport], language: crate::language::Language, units: crate::units::Units) -> String {
    match views.split_first() {
        None => String::new(),
        Some((first, rest)) if rest.iter().all(|v| v.scale == first.scale) => units.scale(first.scale),
        Some(_) => language.word(msg!("AS INDICATED")).into(),
    }
}

/// A title block read from DXF drawing `dxf`, whose unit is `mm` millimetres (a drawing of the title block at full size on
/// paper: 1 for one drawn in mm, 10 in cm): its lines, arcs and circles as lines, its solid hatches as fills, its texts as
/// texts, moved so its extents' bottom left corner is the title block's; its box, those extents; and its fields, each key its
/// texts name that isn't automatic, as each sheet's. And what was left out, counted by kind.
pub fn from_dxf(dxf: &Dxf, mm: f64) -> (TitleBlock, BTreeMap<String, usize>) {
    let mut tb = TitleBlock {
        font: arial(),
        width: 0.0,
        height: 0.0,
        drawing_area: None,
        template_border: false,
        lines: Vec::new(),
        fills: Vec::new(),
        texts: Vec::new(),
        fields: Vec::new(),
    };
    let mut left_out: BTreeMap<String, usize> = BTreeMap::new();
    let mut attributes: BTreeMap<String, String> = BTreeMap::new();
    let k = |p: &P2| P2(p.0 * mm, p.1 * mm);
    let mut lo = P2(f64::INFINITY, f64::INFINITY);
    let mut hi = P2(f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut grow = |p: P2| {
        lo = P2(lo.0.min(p.0), lo.1.min(p.1));
        hi = P2(hi.0.max(p.0), hi.1.max(p.1));
    };
    for e in dxf.iter() {
        let e = &*e;
        let hidden = dxf.layer(&e.layer).is_some_and(|l| l.off || l.frozen);
        if hidden {
            *left_out.entry("on a layer turned off or frozen".into()).or_default() += 1;
            continue;
        }
        let weight = e.weight.or_else(|| dxf.layer(&e.layer).and_then(|l| l.weight));
        let pen = weight.map_or(Pen::FINE, Pen::nearest);
        // Its colour, or its layer's; the drawing's ink (index 7) and a block's are none, the ink.
        let own = match e.color {
            dxf::Color::ByLayer => dxf.layer(&e.layer).map_or(dxf::Color::Index(7), |l| l.color),
            c => c,
        };
        let color = own.rgb().map(|Rgb(r, g, b)| [r, g, b]);
        match &e.shape {
            Shape::Text { at, height, angle, text, align, tag, .. } => {
                let size = (height * mm).clamp(MIN_LETTERING, MAX_LETTERING);
                // To its baseline: a text that hangs from its point (top), or is centred on it, stands lower.
                let drop = match align.v {
                    Vertical::Top => size,
                    Vertical::Middle => size / 2.0,
                    Vertical::Bottom | Vertical::Baseline => 0.0,
                };
                let (s, c) = angle.to_radians().sin_cos();
                let at = k(at) + P2(drop * s, -drop * c);
                grow(at);
                let align = match align.h {
                    Horizontal::Left => Align::Left,
                    Horizontal::Center => Align::Center,
                    Horizontal::Right => Align::Right,
                };
                let text: String = text.chars().filter(|c| *c != '\n' && *c != '\r').take(MAX_TEXT).collect();
                // A block's attribute is a field of its tag, what it says the field's default.
                match tag.as_deref().map(str::to_ascii_uppercase).filter(|t| valid_key(t) && !is_auto(t)) {
                    Some(key) => {
                        attributes.entry(key.clone()).or_insert(text);
                        tb.texts.push(Text { at, text: format!("{{{key}}}"), size, angle: *angle, align, color, width_factor: 1.0 });
                    }
                    None => tb.texts.push(Text { at, text, size, angle: *angle, align, color, width_factor: 1.0 }),
                }
            }
            Shape::Fill { rings, solid: true, .. } => {
                let rings: Vec<Vec<P2>> = rings.iter().filter(|r| r.len() >= 3).map(|r| r.iter().map(k).collect()).collect();
                rings.iter().flatten().for_each(|p| grow(*p));
                if !rings.is_empty() {
                    tb.fills.push(Fill { rings, color });
                }
            }
            Shape::Fill { solid: false, .. } => *left_out.entry("patterned hatch".into()).or_default() += 1,
            Shape::Point(_) => *left_out.entry("point".into()).or_default() += 1,
            shape => {
                for (pts, closed) in crate::cad::paths(shape) {
                    let points: Vec<P2> = pts.iter().map(k).collect();
                    points.iter().for_each(|p| grow(*p));
                    if points.len() >= 2 {
                        tb.lines.push(Stroke { points, closed, pen, color });
                    }
                }
            }
        }
    }
    for (what, n) in &dxf.left_out {
        *left_out.entry(what.clone()).or_default() += n;
    }
    if lo.0.is_finite() && hi.0.is_finite() {
        tb.width = hi.0 - lo.0;
        tb.height = hi.1 - lo.1;
        tb.moved(P2(-lo.0, -lo.1));
    }
    let keys: BTreeSet<String> = tb.texts.iter().flat_map(|t| keys_in(&t.text)).filter(|k| !is_auto(k)).collect();
    tb.fields = keys
        .into_iter()
        .map(|key| {
            let default = attributes.get(&key).cloned().unwrap_or_default();
            Field { key, label: String::new(), scope: Scope::Sheet, default }
        })
        .collect();
    (tb, left_out)
}

/// A title block read from a DXF: it, what was left out by kind, and a note on how it was read, if one is wanted.
pub struct Read {
    pub title_block: TitleBlock,
    pub left_out: BTreeMap<String, usize>,
    pub note: Option<String>,
}

/// [`from_dxf`] of DXF text, a title block drawn in `units` (`auto`: the file's own, else mm); and, when the drawing names
/// no unit and none was given, a note that says it was read in mm, and how big that made it.
pub fn read_dxf(bytes: &[u8], units: Option<f64>) -> Result<Read, String> {
    let dxf = if dxf::dwg::is_dwg(bytes) { dxf::dwg::read(bytes)?.0 } else { dxf::read(bytes)? };
    let mm = units.or(dxf.scale).unwrap_or(1.0);
    let (tb, left_out) = from_dxf(&dxf, mm);
    let note = (units.is_none() && dxf.scale.is_none()).then(|| {
        format!(
            "the drawing names no unit (its $INSUNITS), so it was read in mm: {:.1} by {:.1} mm on paper; if it was drawn in cm or \
             m, read it again with `units`",
            tb.width, tb.height
        )
    });
    Ok(Read { title_block: tb, left_out, note })
}

#[cfg(test)]
mod tests {
    use std::io::Read as _;

    use serde_json::{Value, json};

    use super::*;
    use crate::model::Sheet;

    fn field(key: &str, scope: Scope, default: &str) -> Field {
        Field { key: key.into(), label: String::new(), scope, default: default.into() }
    }

    fn sheet(m: &mut Model, number: &str, title_block: &str, fields: &[(&str, &str)]) -> crate::model::Id {
        let fields = fields.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        m.insert(Element::Sheet(Sheet {
            number: number.into(),
            name: number.into(),
            size: "A3".into(),
            title_block: title_block.into(),
            fields,
        }))
    }

    #[test]
    fn a_title_block_with_a_client_field_still_opens() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/baseline/saved/ours-33-documents.bimcraft.gz");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(file).unwrap()).read_to_string(&mut text).unwrap();
        // Its title block has a client field of the project's; a number of each sheet's with a default, and a sheet that gives one.
        let mut v: Value = serde_json::from_str(&text).unwrap();
        let number = json!({"key": "PROJECT_NUMBER", "scope": "sheet", "default": "2024-07"});
        v["title_blocks"]["Fixture title"]["fields"].as_array_mut().unwrap().push(number);
        let id = v["next_id"].as_u64().unwrap();
        let mut own = v["elements"]["100074"].clone();
        own["guid"] = json!(Guid::new());
        own["number"] = json!("F-02");
        own["fields"] = json!({"PROJECT_NUMBER": "2024-08"});
        v["elements"][id.to_string()] = own;
        v["next_id"] = json!(id + 1);
        let text = v.to_string();

        let m = Model::from_json(&text).unwrap();
        m.check().unwrap();
        assert_eq!(m.title_blocks["Fixture title"].fields.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), ["DRAWN"]);
        assert_eq!(m.project_info().map(|(_, i)| (i.client.as_str(), i.number.as_str())), Some(("Nobody", "")));
        let said = |id: u64, key: &str| values(&m, id, "").get(key).cloned().unwrap_or_default();
        for (id, number, drawn) in [(100_074, "2024-07", "XY"), (id, "2024-08", "-")] {
            assert_eq!(said(id, "CLIENT"), "Nobody");
            assert_eq!((said(id, "PROJECT_NUMBER").as_str(), said(id, "DRAWN").as_str()), (number, drawn));
            assert_eq!(said(id, "DATE"), "2026-01-01");
        }
        let again = Model::from_json(&text).unwrap();
        assert_eq!(serde_json::to_string(&m).unwrap(), serde_json::to_string(&again).unwrap());
        // From entries of before, the same, each time.
        let kept = crate::sync_settings::stored(&v).to_string();
        let [m, again] = [0, 1].map(|_| crate::merge::open_text(&kept).unwrap());
        assert_eq!(m.1.refused, Vec::new());
        for (id, number, drawn) in [(100_074, "2024-07", "XY"), (id, "2024-08", "-")] {
            let of = values(&m.0, id, "");
            assert_eq!([&of["CLIENT"], &of["PROJECT_NUMBER"], &of["DRAWN"]], ["Nobody", number, drawn]);
        }
        assert_eq!(m.0.to_json(), again.0.to_json());

        // A client longer than the information's field holds: it opens, and the sheets letter all of it.
        let long = "x".repeat(300);
        v["title_values"]["CLIENT"] = json!(long);
        let m = Model::from_json(&v.to_string()).unwrap();
        m.check().unwrap();
        assert_eq!(m.project_info().map(|(_, i)| i.client.len()), Some(crate::model::MAX_TEXT));
        for id in [100_074, id] {
            assert_eq!(values(&m, id, "").get("CLIENT"), Some(&long));
        }
    }

    /// A project of `sheets`, each its title block and its fields, whose title block `One` letters the client and the number, and
    /// whose information says `client`; converted, with what each sheet says of [`crate::project_info::TITLE_KEYS`] unchanged.
    fn from_sheets(sheets: &[(&str, &[(&str, &str)])], client: &str) -> (Model, Vec<crate::model::Id>) {
        let mut m = Model::new("P");
        let text = |t: &str| serde_json::from_value::<Text>(json!({"at": [5, 5], "text": t, "size": 3})).unwrap();
        let one = TitleBlock { texts: vec![text("For {client}"), text("{PROJECT_NUMBER}")], ..TitleBlock::default() };
        m.title_blocks = BTreeMap::from([("One".to_string(), one), ("Bare".to_string(), TitleBlock::default())]);
        if !client.is_empty() {
            m.set_info("client", client.into());
        }
        let ids: Vec<_> = (1..).zip(sheets).map(|(n, (of, fields))| sheet(&mut m, &format!("A{n}"), of, fields)).collect();
        let letters = |m: &Model| -> Vec<Vec<String>> {
            let of = |id: &crate::model::Id| {
                let s = m.sheet(*id).unwrap();
                let info = m.project_info().map(|(_, i)| i.clone()).unwrap_or_default();
                match m.title_blocks.get(&s.title_block) {
                    Some(tb) => tb.texts.iter().map(|t| fill(&t.text, &values(m, *id, "")).trim().to_string()).collect(),
                    None if s.has_no_title_block() => Vec::new(),
                    None => vec![info.client, info.number, info.status, info.issue_date],
                }
            };
            ids.iter().map(of).collect()
        };
        let before = letters(&m);
        m.information_from_sheets();
        assert_eq!(letters(&m), before);
        let once = m.clone();
        m.information_from_sheets();
        assert!(m == once, "a second time changes nothing");
        (m, ids)
    }

    #[test]
    fn what_every_sheet_says_of_the_project_is_the_informations() {
        let client = |m: &Model| m.project_info().map(|(_, i)| i.client.clone()).unwrap_or_default();
        let own = |m: &Model, id| m.sheet(id).unwrap().fields.get("CLIENT").cloned();
        // One sheet: corrected in the information, it is corrected on the sheet.
        let (mut m, ids) = from_sheets(&[("One", &[("CLIENT", "ACME"), ("PHASE", "2")])], "");
        assert_eq!(client(&m), "ACME");
        assert_eq!(m.sheet(ids[0]).unwrap().fields, BTreeMap::from([("PHASE".to_string(), "2".to_string())]));
        m.set_info("client", "Other".into());
        assert_eq!(values(&m, ids[0], "")["CLIENT"], "Other");
        // Two that agree, one that letters no client, and one with no title block at all.
        let (m, ids) =
            from_sheets(&[("One", &[("CLIENT", "ACME")]), ("One", &[("CLIENT", "ACME ")]), ("Bare", &[("CLIENT", "")]), (NONE, &[])], "");
        assert_eq!(client(&m), "ACME");
        assert!(ids.iter().all(|id| own(&m, *id).is_none()));
        // The information says the same.
        let (m, ids) = from_sheets(&[("One", &[("CLIENT", "ACME")]), ("One", &[])], "ACME");
        assert_eq!((client(&m), own(&m, ids[0])), ("ACME".to_string(), None));
    }

    #[test]
    fn sheets_that_differ_keep_their_own() {
        let info = |m: &Model| m.project_info().map(|(_, i)| (i.client.clone(), i.number.clone())).unwrap_or_default();
        let kept = |sheets: &[(&str, &[(&str, &str)])], client: &str| {
            let (m, ids) = from_sheets(sheets, client);
            assert_eq!(info(&m), (client.to_string(), String::new()), "{sheets:?}");
            for (id, (_, fields)) in ids.iter().zip(sheets) {
                let own = &m.sheet(*id).unwrap().fields;
                assert!(fields.iter().all(|(k, v)| own.get(*k).is_some_and(|o| o == v)), "{sheets:?}: {own:?}");
            }
        };
        kept(&[("One", &[("CLIENT", "ACME")]), ("One", &[("CLIENT", "Other")])], "");
        // The information says another.
        kept(&[("One", &[("CLIENT", "ACME")]), ("One", &[("CLIENT", "ACME")])], "Other");
        // One that says none letters it, and would say it now: by its title block, or in the built-in title box.
        kept(&[("One", &[("CLIENT", "ACME")]), ("One", &[])], "");
        kept(&[("One", &[("CLIENT", "ACME")]), ("", &[("CLIENT", "ACME")])], "");
        // More than the information holds, or lines where it has one.
        let long = "x".repeat(crate::model::MAX_TEXT + 1);
        kept(&[("One", &[("CLIENT", &long)])], "");
        kept(&[("One", &[("CLIENT", "ACME\nLtd")])], "");
        // Each key by itself.
        let (m, ids) = from_sheets(
            &[("One", &[("CLIENT", "ACME"), ("PROJECT_NUMBER", "7")]), ("One", &[("CLIENT", "Other"), ("PROJECT_NUMBER", "7")])],
            "",
        );
        assert_eq!(info(&m), (String::new(), "7".to_string()));
        assert_eq!(m.sheet(ids[1]).unwrap().fields, BTreeMap::from([("CLIENT".to_string(), "Other".to_string())]));
    }

    /// The project's file and its stored entries give the same, each once and for all.
    #[test]
    fn the_client_on_the_sheets_of_a_file_or_of_entries_goes_to_the_information() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/baseline/saved/ours-33-documents.bimcraft.gz");
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(file).unwrap()).read_to_string(&mut text).unwrap();
        let mut v: Value = serde_json::from_str(&text).unwrap();
        v["title_values"] = json!({});
        v["title_blocks"]["Fixture title"]["fields"] = json!([{"key": "CLIENT", "scope": "sheet"}]);
        let mut held = 0;
        for e in v["elements"].as_object_mut().unwrap().values_mut().filter(|e| e["category"] == "sheet") {
            if e["title_block"].as_str().is_some_and(|t| !t.is_empty()) {
                e["fields"] = json!({"CLIENT": "ACME"});
                held += 1;
            } else {
                e["title_block"] = json!(NONE);
            }
        }
        assert!(held > 0);
        let from_file = Model::from_json(&v.to_string()).unwrap();
        let (from_entries, said) = crate::merge::open_text(&crate::sync_settings::stored(&v).to_string()).unwrap();
        assert_eq!(said.refused, Vec::new());
        let guid = |m: &Model| m.project_info().map(|(id, i)| (m.guid(id), i.client.clone()));
        assert_eq!(guid(&from_file).unwrap().1, "ACME");
        assert_eq!(guid(&from_file), guid(&from_entries));
        for m in [&from_file, &from_entries] {
            assert!(m.elements.values().all(|e| !matches!(e, Element::Sheet(s) if s.fields.contains_key("CLIENT"))));
        }
        // Given to a sheet since, it is the sheet's own, and stays so.
        let mut m = from_file;
        let id = *m.elements.iter().find(|(_, e)| matches!(e, Element::Sheet(s) if s.title_block == "Fixture title")).unwrap().0;
        if let Some(Element::Sheet(s)) = m.elements.get_mut(id) {
            s.fields.insert("CLIENT".into(), "ACME".into());
        }
        let again = Model::from_json(&m.to_json().unwrap()).unwrap();
        assert_eq!(again.sheet(id).unwrap().fields.get("CLIENT").map(String::as_str), Some("ACME"));
    }

    #[test]
    fn a_title_value_of_spaces_stays_a_blank_over_the_fields_default() {
        let mut m = Model::new("P");
        let one = TitleBlock { fields: vec![field("CLIENT", Scope::Project, "ACME")], ..TitleBlock::default() };
        m.title_blocks = BTreeMap::from([("One".to_string(), one)]);
        m.title_values = BTreeMap::from([("CLIENT".to_string(), "  ".to_string())]);
        let a = sheet(&mut m, "A1", "One", &[]);
        m.information_from_title_blocks();
        assert_eq!(values(&m, a, "").get("CLIENT").map(|v| v.trim()), Some(""));
        assert!(m.title_values.is_empty() && m.sheet(a).unwrap().fields.is_empty(), "a client said later is lettered");
    }

    #[test]
    fn each_sheet_letters_what_it_did_once_the_information_holds_the_projects_fields() {
        let mut m = Model::new("P");
        let with = |fields: Vec<Field>| TitleBlock { fields, ..TitleBlock::default() };
        let one =
            with(vec![field("client", Scope::Project, "ACME"), field("AUTHOR", Scope::Sheet, "A.B."), field("PHASE", Scope::Sheet, "1")]);
        let two = with(vec![field("CLIENT", Scope::Project, "Other"), field("BUILDING", Scope::Project, "Tower")]);
        m.title_blocks = BTreeMap::from([("One".to_string(), one), ("Two".to_string(), two)]);
        let long = "x".repeat(crate::model::MAX_TEXT + 1);
        m.title_values = BTreeMap::from([("BUILDING".to_string(), long.clone()), ("PROJECT_STATUS".to_string(), "Draft".to_string())]);
        let a = sheet(&mut m, "A1", "One", &[("CLIENT", "never lettered")]);
        let b = sheet(&mut m, "A2", "One", &[("AUTHOR", "C.D.")]);
        // As a file names it, by its GUID.
        m.sync_library();
        let guid = m.library.guid(&Kind::TitleBlock, "Two").unwrap().to_string();
        let c = sheet(&mut m, "A3", &guid, &[]);
        m.information_from_title_blocks();

        assert_eq!(m.title_blocks["One"].fields.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), ["PHASE"]);
        assert!(m.title_blocks["Two"].fields.is_empty() && m.title_values.is_empty());
        let (_, info) = m.project_info().unwrap();
        assert_eq!((info.client.as_str(), info.status.as_str(), info.author.as_str()), ("ACME", "Draft", ""));
        assert!(info.check("it").is_ok(), "no longer than a field holds");
        let own = |id| &m.sheet(id).unwrap().fields;
        assert_eq!(*own(a), BTreeMap::from([("AUTHOR".to_string(), "A.B.".to_string())]));
        assert_eq!(*own(b), BTreeMap::from([("AUTHOR".to_string(), "C.D.".to_string())]));
        assert_eq!(*own(c), BTreeMap::from([("BUILDING".to_string(), long), ("CLIENT".to_string(), "Other".to_string())]));
        let before = m.clone();
        m.information_from_title_blocks();
        assert!(m == before, "a second time changes nothing");
    }

    #[test]
    fn keys_are_found_and_filled_in() {
        assert_eq!(keys_in("Client: {client} — {SHEET_NUMBER}/{SHEET_COUNT} {not a key} {}"), ["CLIENT", "SHEET_NUMBER", "SHEET_COUNT"]);
        let values = BTreeMap::from([("CLIENT".to_string(), "ACME".to_string())]);
        assert_eq!(fill("Client: {client} {NOPE} {x y} {", &values), "Client: ACME {NOPE} {x y} {");
    }

    #[test]
    fn a_text_becomes_a_field_that_says_what_it_said() {
        let mut tb = TitleBlock::default();
        let i = tb.texts.len();
        tb.texts.push(Text {
            at: P2(4.0, 20.0),
            text: "Rua XV de Novembro, nº 01".into(),
            size: 2.5,
            angle: 0.0,
            align: Align::Left,
            color: None,
            width_factor: 1.0,
        });
        let key = key_for("Endereço da obra:");
        assert_eq!(key, "ENDERECO_DA_OBRA");
        tb.make_field(i, &key, Scope::Project).unwrap();
        assert_eq!(tb.texts[i].text, "{ENDERECO_DA_OBRA}");
        let f = tb.field("ENDERECO_DA_OBRA").unwrap();
        assert_eq!((f.scope, f.default.as_str()), (Scope::Project, "Rua XV de Novembro, nº 01"));
        assert!(tb.make_field(i, "endereco_da_obra", Scope::Sheet).unwrap_err().contains("already"));
        assert!(tb.make_field(0, "DATE", Scope::Sheet).unwrap_err().contains("automatic"));
        assert!(tb.make_field(99, "X", Scope::Sheet).unwrap_err().contains("no text"));
        assert_eq!(key_for("— 01 —"), "FIELD");
        assert_eq!(key_for("Data"), "DATA");
        assert!(tb.check("T").is_ok());
    }

    #[test]
    fn a_text_is_made_a_field_under_a_free_key_and_back_into_the_text_it_was() {
        let mut tb = TitleBlock::default();
        let n = tb.texts.len();
        for s in ["Planta Baixa Térreo", "Planta baixa térreo", "{CLIENTE} e {DATE}"] {
            tb.texts.push(Text {
                at: P2(4.0, 4.0),
                text: s.into(),
                size: 2.5,
                angle: 0.0,
                align: Align::Left,
                color: None,
                width_factor: 1.0,
            });
        }
        assert_eq!(whole_key(" {planta} "), Some("PLANTA".into()));
        assert_eq!(whole_key("{CLIENTE} e {DATE}"), None);
        assert_eq!(whole_key("Planta"), None);
        let key = tb.free_key(&tb.texts[n].text.clone());
        tb.make_field(n, &key, Scope::Sheet).unwrap();
        // The same words again get a key of their own.
        let again = tb.free_key(&tb.texts[n + 1].text.clone());
        assert_eq!((key.as_str(), again.as_str()), ("PLANTA_BAIXA_TERREO", "PLANTA_BAIXA_TERREO_2"));
        tb.make_field(n + 1, &again, Scope::Sheet).unwrap();
        // Back to the text it was; its field goes when no other text names it.
        tb.texts.push(Text { at: P2(4.0, 8.0), text: "{PLANTA_BAIXA_TERREO}".into(), ..tb.texts[n].clone() });
        tb.make_text(n).unwrap();
        assert_eq!(tb.texts[n].text, "Planta Baixa Térreo");
        assert!(tb.field("PLANTA_BAIXA_TERREO").is_some(), "another text still names it");
        tb.make_text(n + 3).unwrap();
        assert!(tb.field("PLANTA_BAIXA_TERREO").is_none());
        assert!(tb.make_text(n + 2).unwrap_err().contains("isn't a field"));
        assert!(tb.make_text(99).unwrap_err().contains("no text"));
    }

    #[test]
    fn a_texts_outline_is_where_it_letters_turned_with_it() {
        let t = Text { at: P2(10.0, 5.0), text: "ABC".into(), size: 2.0, angle: 0.0, align: Align::Right, color: None, width_factor: 1.0 };
        let [a, b, _, d] = t.outline("Arial", "ABC");
        assert!((b.0 - 10.0).abs() < 1e-9 && a.0 < 10.0 && a.1 < 5.0 && d.1 > 5.0 + 2.0, "{a:?} {b:?} {d:?}");
        let t = Text { angle: 90.0, align: Align::Left, ..t };
        let [a, b, ..] = t.outline("Arial", "ABC");
        assert!((b.1 - a.1) > 0.0 && (b.0 - a.0).abs() < 1e-9, "it runs up the page");
    }

    #[test]
    fn dates_are_written_as_the_language_writes_them() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_399), (2025, 11, 7));
        assert_eq!(civil(11_016), (2000, 2, 29));
        assert_eq!(date(Language::Portuguese, 2026, 11, 7), "07/11/2026");
        assert_eq!(date(Language::English, 2026, 11, 7), "2026-11-07");
        assert_eq!(date(Language::German, 2026, 11, 7), "07.11.2026");
    }

    #[test]
    fn the_latest_revision_is_the_longest_then_the_last() {
        assert_eq!(latest(["Rev 2", "Rev 10", "Rev 9"].into_iter()), Some("Rev 10"));
        assert_eq!(latest(["A", "C", "B", " "].into_iter()), Some("C"));
        assert_eq!(latest(std::iter::empty()), None);
    }

    #[test]
    fn sheet_numbers_sort_as_read() {
        let mut n = vec!["A10", "A2", "A1", "B1"];
        n.sort_by(|a, b| natural(a, b));
        assert_eq!(n, ["A1", "A2", "A10", "B1"]);
    }

    #[test]
    fn a_title_block_is_checked() {
        assert!(TitleBlock::default().check("T").is_ok());
        let mut tb = TitleBlock::default();
        tb.fields.push(Field { key: "architect".into(), label: String::new(), scope: Scope::Project, default: String::new() });
        tb.fields.push(Field { key: "ARCHITECT".into(), label: String::new(), scope: Scope::Sheet, default: String::new() });
        assert!(tb.check("T").unwrap_err().contains("defined twice"));
        // The project's information fills CLIENT, so a title block needn't define it.
        let mut tb = TitleBlock::default();
        tb.fields.push(Field { key: "CLIENT".into(), label: String::new(), scope: Scope::Project, default: String::new() });
        assert!(tb.check("T").unwrap_err().contains("automatic"));
        let mut tb = TitleBlock::default();
        tb.fields.push(Field { key: "DATE".into(), label: String::new(), scope: Scope::Sheet, default: String::new() });
        assert!(tb.check("T").unwrap_err().contains("automatic"));
        let tb = TitleBlock { width: 0.0, ..TitleBlock::default() };
        assert!(tb.check("T").unwrap_err().contains("width"));
    }

    #[test]
    fn a_dxf_title_block_comes_in_at_its_corner_with_its_fields() {
        let dxf = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n\
                   0\nLINE\n8\nCT_SELO\n10\n100\n20\n50\n11\n280\n21\n50\n\
                   0\nLINE\n8\nCT_SELO\n10\n100\n20\n100\n11\n280\n21\n100\n\
                   0\nTEXT\n8\nCT_TEXTO\n10\n105\n20\n90\n40\n3\n1\nCliente: {CLIENTE}\n\
                   0\nTEXT\n8\nCT_TEXTO\n10\n105\n20\n60\n40\n2.5\n1\nFolha {SHEET_INDEX}/{SHEET_COUNT}\n\
                   0\nENDSEC\n0\nEOF\n";
        let Read { title_block: tb, note, .. } = read_dxf(dxf.as_bytes(), None).unwrap();
        assert!(note.is_none(), "the drawing says it's in mm");
        assert_eq!((tb.width, tb.height), (180.0, 50.0));
        assert_eq!(tb.lines.len(), 2);
        assert_eq!(tb.lines[0].points, [P2(0.0, 0.0), P2(180.0, 0.0)]);
        assert_eq!(tb.texts[0].at, P2(5.0, 40.0));
        assert_eq!(tb.fields.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), ["CLIENTE"]);
        assert_eq!(tb.texts[0].text, "Cliente: {CLIENTE}", "a single line's braces are its own");
        assert_eq!(tb.texts[0].color, None, "the drawing's ink is the ink");
        assert!(tb.check("ESCRITORIO").is_ok());
        // In cm, it's ten times the size.
        let tb = read_dxf(dxf.as_bytes(), Some(10.0)).unwrap().title_block;
        assert_eq!((tb.width, tb.height), (1800.0, 500.0));
    }
}
