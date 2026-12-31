//! Appearance: what a material is like in light, as Revit's Appearance tab says it: its colour, how rough and how much of a
//! metal it is, what passes through it, what it gives out, and the maps that vary these over a tile of its real size. Metal and
//! roughness as glTF 2.0 and its extensions have them, so a renderer needs no conversion.
//!
//! Every field may be left out: [`Appearance::surface`] fills in what isn't said from the material's name, class, colour,
//! transparency and texture, so a material without an appearance still looks like what it's called. The same fields, by the same
//! names, are a library's `material.json`, whose maps are file names; a project's are the SHA-256 of the files
//! ([`Appearance::with_maps`]), which a host serves.

use serde::{Deserialize, Serialize};

use crate::model::{MAX_TEXT, Material};
use crate::texture::Kind;

/// The shortest and the longest side of a tile, mm, as a texture's (`texture.rs`).
const TILE: (f64, f64) = (1.0, 1e6);
/// The deepest a height map may be, mm.
const MAX_RELIEF: f64 = 1_000.0;
/// The farthest light may go before it's tinted, mm.
const MAX_TINT: f64 = 1e6;
/// The brightest a surface may glow, cd/m²: past the sun's disc nothing in a building does.
const MAX_LUMINANCE: f64 = 2e9;
/// What light bends by: air to past diamond.
const IOR: (f64, f64) = (1.0, 3.0);
/// Glass and most dull things, when nothing is said.
const USUAL_IOR: f64 = 1.5;

/// What a material is made of, as an architect sorts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Class {
    Wood,
    Stone,
    Concrete,
    Metal,
    Glass,
    Paint,
    Plaster,
    Tile,
    Fabric,
    Leather,
    Plastic,
    Ground,
    Plant,
    Water,
}

impl Class {
    pub const ALL: [Class; 14] = [
        Class::Wood,
        Class::Stone,
        Class::Concrete,
        Class::Metal,
        Class::Glass,
        Class::Paint,
        Class::Plaster,
        Class::Tile,
        Class::Fabric,
        Class::Leather,
        Class::Plastic,
        Class::Ground,
        Class::Plant,
        Class::Water,
    ];

    /// Its name in commands and files, and on the screen in English.
    pub fn name(self) -> &'static str {
        match self {
            Class::Wood => "Wood",
            Class::Stone => "Stone",
            Class::Concrete => "Concrete",
            Class::Metal => "Metal",
            Class::Glass => "Glass",
            Class::Paint => "Paint",
            Class::Plaster => "Plaster",
            Class::Tile => "Tile",
            Class::Fabric => "Fabric",
            Class::Leather => "Leather",
            Class::Plastic => "Plastic",
            Class::Ground => "Ground",
            Class::Plant => "Plant",
            Class::Water => "Water",
        }
    }

    /// The class called `name`, whatever its capitals; Revit's own class names too.
    pub fn named(name: &str) -> Option<Class> {
        let name = name.trim();
        if let Some(c) = Class::ALL.into_iter().find(|c| c.name().eq_ignore_ascii_case(name)) {
            return Some(c);
        }
        let as_revit = [
            ("Masonry", Class::Stone),
            ("Ceramic", Class::Tile),
            ("Textile", Class::Fabric),
            ("Earth", Class::Ground),
            ("Liquid", Class::Water),
            ("Paint/Coating", Class::Paint),
        ];
        as_revit.into_iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, c)| c)
    }

    /// The class a material's name tells of: the last of its words that names one, since a name ends in what a thing is ("Glass
    /// mosaic tile", "Metal roof tile") as often as it starts with it. A name after a comma only describes, so what comes before
    /// the first comma is asked first.
    pub fn told_by(name: &str) -> Option<Class> {
        let short: String = name.chars().take(MAX_TEXT).collect::<String>().to_lowercase();
        let find = |part: &str| part.split(|c: char| !c.is_alphanumeric()).filter_map(word).next_back();
        let head = short.split([',', '(', ';']).next().unwrap_or_default();
        find(head).or_else(|| find(&short))
    }

    /// How a surface of it is when nothing more is said: roughness, metalness, sheen, translucency.
    fn usual(self) -> [f64; 4] {
        match self {
            Class::Wood => [0.55, 0.0, 0.0, 0.0],
            Class::Stone => [0.6, 0.0, 0.0, 0.0],
            Class::Concrete => [0.75, 0.0, 0.0, 0.0],
            Class::Metal => [0.4, 1.0, 0.0, 0.0],
            Class::Glass => [0.0, 0.0, 0.0, 0.0],
            Class::Paint => [0.8, 0.0, 0.0, 0.0],
            Class::Plaster => [0.85, 0.0, 0.0, 0.0],
            Class::Tile => [0.25, 0.0, 0.0, 0.0],
            Class::Fabric => [0.9, 0.0, 0.3, 0.0],
            Class::Leather => [0.5, 0.0, 0.0, 0.0],
            Class::Plastic => [0.4, 0.0, 0.0, 0.0],
            Class::Ground => [0.95, 0.0, 0.0, 0.0],
            Class::Plant => [0.6, 0.0, 0.0, 0.4],
            Class::Water => [0.03, 0.0, 0.0, 0.0],
        }
    }
}

/// The class a word names, in lower case: the interface's languages' common words for what a building is made of.
fn word(w: &str) -> Option<Class> {
    // A plural is its singular.
    let one = w.strip_suffix('s').filter(|w| w.chars().count() > 3).unwrap_or(w);
    let is = |list: &[&str]| list.contains(&w) || list.contains(&one);
    const WOOD: &[&str] = &[
        "wood",
        "timber",
        "oak",
        "walnut",
        "ash",
        "teak",
        "cedar",
        "pine",
        "birch",
        "maple",
        "beech",
        "cherry",
        "mahogany",
        "plywood",
        "mdf",
        "osb",
        "chipboard",
        "parquet",
        "veneer",
        "laminate",
        "decking",
        "bamboo",
        "madeira",
        "carvalho",
        "holz",
        "eiche",
        "bois",
        "chêne",
        "madera",
        "roble",
        "خشب",
    ];
    const STONE: &[&str] = &[
        "stone",
        "marble",
        "granite",
        "travertine",
        "limestone",
        "sandstone",
        "slate",
        "basalt",
        "terrazzo",
        "onyx",
        "quartz",
        "brick",
        "masonry",
        "pedra",
        "mármore",
        "granito",
        "tijolo",
        "stein",
        "ziegel",
        "naturstein",
        "pierre",
        "brique",
        "piedra",
        "ladrillo",
        "حجر",
        "رخام",
        "طوب",
    ];
    const CONCRETE: &[&str] =
        &["concrete", "cement", "screed", "block", "blockwork", "concreto", "betão", "beton", "béton", "hormigón", "خرسانة"];
    const METAL: &[&str] = &[
        "metal",
        "steel",
        "aluminium",
        "aluminum",
        "iron",
        "copper",
        "brass",
        "bronze",
        "zinc",
        "chrome",
        "corten",
        "titanium",
        "gold",
        "silver",
        "aço",
        "alumínio",
        "cobre",
        "stahl",
        "acier",
        "acero",
        "معدن",
        "حديد",
        "ألمنيوم",
    ];
    const GLASS: &[&str] = &["glass", "glazing", "vidro", "glas", "verre", "vidrio", "زجاج"];
    const PAINT: &[&str] = &["paint", "painted", "lacquer", "coating", "coated", "tinta", "pintura", "farbe", "peinture", "دهان"];
    const PLASTER: &[&str] =
        &["plaster", "render", "stucco", "gypsum", "drywall", "plasterboard", "reboco", "gesso", "putz", "gips", "plâtre", "yeso", "جبس"];
    const TILE: &[&str] = &[
        "tile",
        "ceramic",
        "porcelain",
        "mosaic",
        "zellige",
        "terracotta",
        "azulejo",
        "cerâmica",
        "fliese",
        "fliesen",
        "carrelage",
        "بلاط",
    ];
    const FABRIC: &[&str] = &[
        "fabric",
        "linen",
        "cotton",
        "wool",
        "velvet",
        "carpet",
        "textile",
        "felt",
        "curtain",
        "upholstery",
        "tecido",
        "stoff",
        "tissu",
        "tela",
        "قماش",
    ];
    const LEATHER: &[&str] = &["leather", "couro", "leder", "cuir", "cuero", "جلد"];
    const PLASTIC: &[&str] = &[
        "plastic",
        "pvc",
        "vinyl",
        "rubber",
        "membrane",
        "acrylic",
        "polycarbonate",
        "epoxy",
        "hdpe",
        "linoleum",
        "plástico",
        "kunststoff",
        "plastique",
        "بلاستيك",
    ];
    const GROUND: &[&str] = &[
        "asphalt",
        "gravel",
        "sand",
        "soil",
        "earth",
        "ground",
        "paving",
        "paver",
        "topsoil",
        "asfalto",
        "areia",
        "terra",
        "kies",
        "erde",
        "رمل",
        "تربة",
        "أسفلت",
    ];
    const PLANT: &[&str] = &["grass", "lawn", "leaf", "leaves", "foliage", "bark", "plant", "vegetation", "grama", "relva", "rasen", "عشب"];
    const WATER: &[&str] = &["water", "água", "wasser", "agua", "ماء"];
    const LISTS: [(&[&str], Class); 14] = [
        (WOOD, Class::Wood),
        (STONE, Class::Stone),
        (CONCRETE, Class::Concrete),
        (METAL, Class::Metal),
        (GLASS, Class::Glass),
        (PAINT, Class::Paint),
        (PLASTER, Class::Plaster),
        (TILE, Class::Tile),
        (FABRIC, Class::Fabric),
        (LEATHER, Class::Leather),
        (PLASTIC, Class::Plastic),
        (GROUND, Class::Ground),
        (PLANT, Class::Plant),
        (WATER, Class::Water),
    ];
    LISTS.into_iter().find(|(list, _)| is(list)).map(|(_, c)| c)
}

/// Light a surface gives out: its colour, and how bright, cd/m².
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glow {
    pub color: [u8; 3],
    pub luminance: f64,
}

/// The pictures an appearance varies by, each the SHA-256 of its file in lower-case hex (in a library's `material.json`, the
/// file's name): colour (sRGB), normal (green up), occlusion, roughness and metalness in one (red, green, blue), height, opacity.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Maps {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orm: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<String>,
}

impl Maps {
    /// Each map it has, by its field's name.
    pub fn each(&self) -> impl Iterator<Item = (&'static str, &str)> {
        [("color", &self.color), ("normal", &self.normal), ("orm", &self.orm), ("height", &self.height), ("opacity", &self.opacity)]
            .into_iter()
            .filter_map(|(k, m)| m.as_deref().map(|m| (k, m)))
    }

    fn each_mut(&mut self) -> impl Iterator<Item = (&'static str, &mut String)> {
        [
            ("color", &mut self.color),
            ("normal", &mut self.normal),
            ("orm", &mut self.orm),
            ("height", &mut self.height),
            ("opacity", &mut self.opacity),
        ]
        .into_iter()
        .filter_map(|(k, m)| m.as_mut().map(|m| (k, m)))
    }

    pub fn is_empty(&self) -> bool {
        self.each().next().is_none()
    }
}

/// Whose a material is: `own`, or a licence by its SPDX name (`CC0-1.0`), with who made it and where it's from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Licence {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

/// What a material is like in light. What isn't said is worked out ([`Appearance::surface`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    /// What it's called in the library it came from; the project's name for the material is its own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<Class>,
    /// Its colour, sRGB; it multiplies the colour map when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
    /// From a mirror (0) to chalk (1); it multiplies its map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness: Option<f64>,
    /// Bare metal (1) or not (0); it multiplies its map.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metalness: Option<f64>,
    /// How much light bends going in: 1.5 unless said, water's 1.33.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ior: Option<f64>,
    /// How much light passes through it, 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transmission: Option<f64>,
    /// A pane or a sheet: light passes without bending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thin: Option<bool>,
    /// Millimetres of it after which the light that passes has its colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint_distance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<Glow>,
    /// A clear lacquer over it, 0 to 1, and how rough the lacquer is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coat: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coat_roughness: Option<f64>,
    /// A fabric's soft edge, 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheen: Option<f64>,
    /// Light through a leaf or a curtain, scattered, 0 to 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translucency: Option<f64>,
    /// The millimetres one repeat of its maps covers, across and up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile: Option<[f64; 2]>,
    /// Millimetres from the height map's black to its white.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relief: Option<f64>,
    #[serde(default, skip_serializing_if = "Maps::is_empty")]
    pub maps: Maps,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<Licence>,
}

/// An appearance with every number there: what a renderer draws by.
#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    /// What it's made of, when anything tells.
    pub class: Option<Class>,
    pub color: [u8; 3],
    pub roughness: f64,
    pub metalness: f64,
    pub ior: f64,
    pub transmission: f64,
    pub thin: bool,
    /// None: the light that passes is tinted by the whole colour at once, however far it goes.
    pub tint_distance: Option<f64>,
    pub glow: Option<Glow>,
    pub coat: f64,
    pub coat_roughness: f64,
    pub sheen: f64,
    pub translucency: f64,
    pub tile: [f64; 2],
    pub relief: f64,
    pub maps: Maps,
}

/// Whether `name` is a SHA-256 in lower-case hex.
pub fn is_sha256(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

impl Appearance {
    /// Whether nothing is said, and it's all worked out.
    pub fn is_empty(&self) -> bool {
        *self == Appearance::default()
    }

    /// Whether it's sound: every number finite and in its range, its texts of a length, its maps named by the SHA-256 of their
    /// files. The error says which and what it may be.
    pub fn check(&self) -> Result<(), String> {
        self.check_numbers()?;
        for (key, map) in self.maps.each() {
            if !is_sha256(map) {
                return Err(format!("its {key} map isn't named by the SHA-256 of its file, 64 characters of 0-9 and a-f"));
            }
        }
        Ok(())
    }

    fn check_numbers(&self) -> Result<(), String> {
        let within = |what: &str, v: Option<f64>, lo: f64, hi: f64| match v {
            // Not a number is in no range.
            Some(x) if !(lo..=hi).contains(&x) => Err(format!("its {what} is {x}; it's {lo} to {hi}")),
            _ => Ok(()),
        };
        for (what, v) in [
            ("roughness", self.roughness),
            ("metalness", self.metalness),
            ("transmission", self.transmission),
            ("coat", self.coat),
            ("coat_roughness", self.coat_roughness),
            ("sheen", self.sheen),
            ("translucency", self.translucency),
        ] {
            within(what, v, 0.0, 1.0)?;
        }
        within("ior", self.ior, IOR.0, IOR.1)?;
        within("relief, mm,", self.relief, 0.0, MAX_RELIEF)?;
        within("tint_distance, mm,", self.tint_distance, 0.001, MAX_TINT)?;
        within("glow's luminance, cd/m²,", self.glow.map(|g| g.luminance), 0.0, MAX_LUMINANCE)?;
        for side in self.tile.into_iter().flatten() {
            within("tile's side, mm,", Some(side), TILE.0, TILE.1)?;
        }
        let texts = self
            .licence
            .iter()
            .flat_map(|l| [("licence's kind", &l.kind), ("licence's author", &l.author), ("licence's source", &l.source)]);
        for (what, text) in texts.chain([("name", &self.name)]) {
            if text.chars().count() > MAX_TEXT {
                return Err(format!("its {what} is longer than {MAX_TEXT} characters"));
            }
        }
        Ok(())
    }

    /// A library's appearance as a project keeps it: each map, a file's name there, by the SHA-256 `sha` gives for it.
    pub fn with_maps(mut self, sha: impl Fn(&str) -> Option<String>) -> Result<Appearance, String> {
        for (key, map) in self.maps.each_mut() {
            *map = sha(map).ok_or_else(|| format!("the library has no file for its {key} map"))?;
        }
        self.check()?;
        Ok(self)
    }

    /// What it all comes to for a material called `name`: what's said here, and the rest worked out from the material. Whatever
    /// the numbers of a file that wasn't checked, those given are in range.
    pub fn surface(&self, name: &str, material: &Material) -> Surface {
        let class = self.class.or_else(|| class_of(name, material));
        let [roughness, metalness, sheen, translucency] = class.map_or([0.7, 0.0, 0.0, 0.0], Class::usual);
        let (roughness, metalness) = finish(name, class, roughness, metalness);
        // A map holds the values themselves: what multiplies it is 1 unless said.
        let mapped = self.maps.orm.is_some();
        let (roughness, metalness) = if mapped { (1.0, 1.0) } else { (roughness, metalness) };
        let unit = |v: Option<f64>, usual: f64| v.filter(|x| x.is_finite()).unwrap_or(usual).clamp(0.0, 1.0);
        let clear = f64::from(material.transparency.min(100)) / 100.0;
        let sheet = class == Some(Class::Glass);
        let transmission = match class {
            // A pane passes all it doesn't reflect; how strongly it tints is in its colour.
            Some(Class::Glass) => 1.0,
            _ => clear,
        };
        let color = match (self.color, sheet) {
            (Some(c), _) => c,
            // Its own colour is what a drawing shows of glass, not what passes through it: the clearer it is said to be, the paler.
            (None, true) => material.color.map(|c| {
                let left = (1.0 - clear).clamp(0.12, 1.0);
                (255.0 - (255.0 - f64::from(c)) * left).round() as u8
            }),
            // Over a colour map, white: the map has the colour.
            (None, false) if self.maps.color.is_some() => [255; 3],
            (None, false) => material.color,
        };
        let usual_tile = material.texture.as_ref().map_or([1000.0; 2], |t| t.size);
        let tile = self.tile.unwrap_or(usual_tile).map(|s| if s.is_finite() { s.clamp(TILE.0, TILE.1) } else { 1000.0 });
        Surface {
            class,
            color,
            roughness: unit(self.roughness, roughness),
            metalness: unit(self.metalness, metalness),
            ior: self
                .ior
                .filter(|x| x.is_finite())
                .unwrap_or(if class == Some(Class::Water) { 1.333 } else { USUAL_IOR })
                .clamp(IOR.0, IOR.1),
            transmission: unit(self.transmission, transmission),
            thin: self.thin.unwrap_or(class != Some(Class::Water)),
            tint_distance: self.tint_distance.filter(|x| x.is_finite() && *x > 0.0),
            glow: self.glow.filter(|g| g.luminance.is_finite() && g.luminance > 0.0),
            coat: unit(self.coat, 0.0),
            coat_roughness: unit(self.coat_roughness, 0.0),
            sheen: unit(self.sheen, sheen),
            translucency: unit(self.translucency, translucency),
            tile,
            relief: self.relief.filter(|x| x.is_finite()).unwrap_or(0.0).clamp(0.0, MAX_RELIEF),
            maps: self.maps.clone(),
        }
    }
}

/// The class of a material that doesn't say: its name's, else its texture's, else glass when it's nearly clear.
pub fn class_of(name: &str, material: &Material) -> Option<Class> {
    Class::told_by(name)
        .or_else(|| material.texture.as_ref().and_then(|t| of_kind(t.kind)))
        .or((material.transparency >= 50).then_some(Class::Glass))
}

fn of_kind(kind: Kind) -> Option<Class> {
    Some(match kind {
        Kind::Brick => Class::Stone,
        Kind::Block | Kind::Concrete => Class::Concrete,
        Kind::Boards => Class::Wood,
        Kind::Plaster => Class::Plaster,
        Kind::Tile | Kind::Roof => Class::Tile,
        Kind::Fabric => Class::Fabric,
        Kind::Metal => Class::Metal,
        Kind::Insulation | Kind::Image => return None,
    })
}

/// How its name says it's finished: "polished", "brushed", "painted"… over its class's usual roughness and metalness.
fn finish(name: &str, class: Option<Class>, roughness: f64, metalness: f64) -> (f64, f64) {
    let name: String = name.chars().take(MAX_TEXT).collect::<String>().to_lowercase();
    let says = |list: &[&str]| name.split(|c: char| !c.is_alphanumeric()).any(|w| list.contains(&w));
    let metal = class == Some(Class::Metal);
    let glass = class == Some(Class::Glass);
    // Paint over metal is paint.
    let metalness = if says(&["painted", "paint", "powder", "coated", "lacquered", "enamelled"]) { 0.0 } else { metalness };
    let roughness = if says(&["polished", "mirror", "gloss", "glossy", "glazed", "chrome"]) {
        if metal { 0.05 } else { roughness.min(0.12) }
    } else if says(&["satin", "eggshell", "honed", "brushed", "anodised", "anodized"]) {
        roughness.min(0.4)
    } else if says(&["frosted", "sandblasted", "etched", "opal"]) {
        roughness.max(0.5)
    } else if !glass && says(&["matt", "matte", "rough", "raw", "flamed", "split"]) {
        roughness.max(0.85)
    } else {
        roughness
    };
    (roughness, metalness)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Model;
    use crate::texture::Texture;

    fn sha(k: u8) -> String {
        format!("{k:02x}").repeat(32)
    }

    fn oak() -> Appearance {
        Appearance {
            class: Some(Class::Wood),
            roughness: Some(1.0),
            metalness: Some(0.0),
            tile: Some([1800.0, 1800.0]),
            relief: Some(3.2),
            maps: Maps { color: Some(sha(1)), normal: Some(sha(2)), orm: Some(sha(3)), height: Some(sha(4)), opacity: None },
            licence: Some(Licence { kind: "own".into(), ..Licence::default() }),
            ..Appearance::default()
        }
    }

    #[test]
    fn an_appearance_keeps_what_it_says_and_leaves_out_what_it_does_not() {
        assert_eq!(serde_json::to_string(&Appearance::default()).unwrap(), "{}");
        assert!(serde_json::from_str::<Appearance>("{}").unwrap().is_empty());
        let a = oak();
        let text = serde_json::to_string(&a).unwrap();
        assert!(!text.contains("glow") && !text.contains("opacity") && !text.contains("color\":["), "{text}");
        assert_eq!(serde_json::from_str::<Appearance>(&text).unwrap(), a);
        assert_eq!(a.check(), Ok(()));
        // A misspelled field is an error, as every type of the model's.
        assert!(serde_json::from_str::<Appearance>(r#"{"rougness": 0.5}"#).is_err());
        assert!(serde_json::from_str::<Appearance>(r#"{"class": "Cheese"}"#).is_err());
    }

    #[test]
    fn a_librarys_material_json_is_read_as_it_is_and_its_files_become_their_sha256() {
        let text = r#"{
            "name": "Linen voile, white, for curtains", "class": "Fabric", "color": [255, 255, 255], "roughness": 1.0, "metalness": 0.0,
            "ior": 1.5, "transmission": 0.0, "thin": true, "tint_distance": 40, "glow": {"color": [255, 200, 150], "luminance": 1200},
            "coat": 0.0, "coat_roughness": 0.1, "sheen": 0.2, "translucency": 0.6, "tile": [240, 240], "relief": 0.61,
            "maps": {"color": "color.png", "normal": "normal.png", "orm": "orm.png", "height": "height.png", "opacity": "opacity.png"},
            "licence": {"kind": "CC0-1.0", "author": "A person", "source": "https://example.org/a"}
        }"#;
        let a: Appearance = serde_json::from_str(text).unwrap();
        // As it lies in the library its maps are files, which a project can't hold.
        assert!(a.check().unwrap_err().contains("SHA-256"));
        let files = ["color.png", "normal.png", "orm.png", "height.png", "opacity.png"];
        let kept = a.clone().with_maps(|f| files.iter().position(|x| *x == f).map(|k| sha(k as u8))).unwrap();
        assert_eq!(kept.check(), Ok(()));
        assert_eq!(kept.maps.each().map(|(k, m)| (k, m.to_string())).last(), Some(("opacity", sha(4))));
        assert!(a.with_maps(|_| None).unwrap_err().contains("no file for its color map"));
    }

    #[test]
    fn hostile_numbers_names_and_texts_are_refused_and_a_surface_of_them_is_still_in_range() {
        let base = Appearance::default;
        let bad = [
            (Appearance { roughness: Some(f64::NAN), ..base() }, "roughness"),
            (Appearance { metalness: Some(1.5), ..base() }, "metalness"),
            (Appearance { transmission: Some(-0.1), ..base() }, "transmission"),
            (Appearance { sheen: Some(f64::INFINITY), ..base() }, "sheen"),
            (Appearance { coat_roughness: Some(2.0), ..base() }, "coat_roughness"),
            (Appearance { translucency: Some(-1e300), ..base() }, "translucency"),
            (Appearance { ior: Some(0.0), ..base() }, "ior"),
            (Appearance { relief: Some(1e9), ..base() }, "relief"),
            (Appearance { tint_distance: Some(0.0), ..base() }, "tint_distance"),
            (Appearance { tile: Some([0.0, 10.0]), ..base() }, "tile"),
            (Appearance { tile: Some([10.0, f64::NAN]), ..base() }, "tile"),
            (Appearance { glow: Some(Glow { color: [1; 3], luminance: f64::INFINITY }), ..base() }, "luminance"),
            (Appearance { name: "x".repeat(MAX_TEXT + 1), ..base() }, "name"),
            (Appearance { licence: Some(Licence { source: "x".repeat(MAX_TEXT + 1), ..Licence::default() }), ..base() }, "source"),
        ];
        for (a, says) in bad {
            let e = a.check().unwrap_err();
            assert!(e.contains(says), "{says}: {e}");
            let s = a.surface("Anything", &Material::default());
            for v in [s.roughness, s.metalness, s.transmission, s.coat, s.coat_roughness, s.sheen, s.translucency] {
                assert!((0.0..=1.0).contains(&v), "{says}: {s:?}");
            }
            assert!((IOR.0..=IOR.1).contains(&s.ior) && (0.0..=MAX_RELIEF).contains(&s.relief), "{says}: {s:?}");
            assert!(s.tile.iter().all(|t| (TILE.0..=TILE.1).contains(t)), "{says}: {s:?}");
            assert!(s.glow.is_none_or(|g| g.luminance.is_finite()) && s.tint_distance.is_none_or(|t| t.is_finite() && t > 0.0));
        }
        // A map's name is a SHA-256 and nothing else: no path, no address, no capitals.
        for name in
            ["", "color.png", "../../etc/passwd", "https://example.org/a.png", &sha(255).to_uppercase(), &"g".repeat(64), &"é".repeat(32)]
        {
            let a = Appearance { maps: Maps { normal: Some(name.to_string()), ..Maps::default() }, ..base() };
            assert!(a.check().unwrap_err().contains("normal map"), "{name}");
        }
    }

    #[test]
    fn a_name_tells_what_a_material_is() {
        for (name, class) in [
            ("Oak, natural, planks 180", Some(Class::Wood)),
            ("Curtain wall glazing", Some(Class::Glass)),
            ("Glass mosaic tiles", Some(Class::Tile)),
            ("Metal, powder-coated black", Some(Class::Metal)),
            ("Paint, white, matt", Some(Class::Paint)),
            ("Brick, painted white", Some(Class::Stone)),
            ("Concrete, polished", Some(Class::Concrete)),
            ("Carpet, loop pile, grey", Some(Class::Fabric)),
            ("Vidro", Some(Class::Glass)),
            ("خرسانة", Some(Class::Concrete)),
            ("LAWN", Some(Class::Plant)),
            ("Generic", None),
            ("", None),
            // Words, not letters: nothing of these is ash, or iron, or sand.
            ("Dashed environment thousand", None),
        ] {
            assert_eq!(Class::told_by(name), class, "{name}");
        }
        assert_eq!(Class::named("masonry"), Some(Class::Stone));
        assert_eq!(Class::ALL.map(|c| Class::named(c.name())), Class::ALL.map(Some));
    }

    #[test]
    fn a_material_without_an_appearance_looks_like_what_it_is_called() {
        let none = Appearance::default();
        let of = |name: &str, m: &Material| none.surface(name, m);
        let plain = Material::default();
        let steel = of("Steel", &plain);
        assert_eq!((steel.metalness, steel.transmission, steel.color), (1.0, 0.0, plain.color));
        assert_eq!(of("Steel, painted", &plain).metalness, 0.0);
        assert!(of("Steel, polished", &plain).roughness < 0.1 && of("Marble, polished", &plain).roughness < 0.2);
        // Glass lets all through and bends none, the paler the clearer it's said to be.
        let blue = Material { color: [100, 150, 200], transparency: 70, ..Material::default() };
        let glass = of("Glass", &blue);
        assert_eq!((glass.transmission, glass.thin, glass.roughness, glass.metalness), (1.0, true, 0.0, 0.0));
        assert!(glass.color[0] > 200 && glass.color[0] < glass.color[2], "{:?}", glass.color);
        // Frosted glass is glass, and rough.
        assert!(of("Glass, frosted", &blue).roughness >= 0.5);
        // What else is said to be see-through is, by as much.
        let mesh = of("Acrylic", &Material { transparency: 40, ..Material::default() });
        assert_eq!((mesh.class, mesh.transmission), (Some(Class::Plastic), 0.4));
        // No name to go by: its texture, then how clear it is.
        let boards = Material { texture: Some(Texture::new(Kind::Boards)), ..Material::default() };
        let s = of("M-01", &boards);
        assert_eq!((s.class, s.tile), (Some(Class::Wood), Kind::Boards.natural()));
        assert_eq!(of("M-02", &Material { transparency: 80, ..Material::default() }).class, Some(Class::Glass));
        assert_eq!(of("M-03", &plain).class, None);
        assert_eq!(of("Water", &plain).ior, 1.333);
    }

    #[test]
    fn what_an_appearance_says_stands_and_a_map_is_multiplied_by_one_unless_said() {
        let m = Material { color: [120, 80, 40], ..Material::default() };
        let s = Appearance { roughness: Some(0.2), ..Appearance::default() }.surface("Concrete", &m);
        assert_eq!((s.roughness, s.metalness, s.color), (0.2, 0.0, m.color));
        let maps = Maps { color: Some(sha(1)), orm: Some(sha(2)), ..Maps::default() };
        let s = Appearance { maps, ..Appearance::default() }.surface("Concrete", &m);
        assert_eq!((s.roughness, s.metalness, s.color), (1.0, 1.0, [255; 3]));
        assert_eq!(oak().surface("Oak", &m).metalness, 0.0);
    }

    #[test]
    fn every_material_of_a_new_project_is_worked_out() {
        let m = Model::new("Test");
        assert!(!m.materials.is_empty());
        let class = |name: &str| m.materials.get(name).map(|x| Appearance::default().surface(name, x).class);
        for (name, want) in [
            ("Brick", Class::Stone),
            ("Concrete block", Class::Concrete),
            ("Timber", Class::Wood),
            ("Gypsum board", Class::Plaster),
            ("Roof tiles", Class::Tile),
            ("Membrane", Class::Plastic),
            ("Porcelain", Class::Tile),
            ("Glass", Class::Glass),
            ("Metal", Class::Metal),
            ("Copper", Class::Metal),
            ("PVC", Class::Plastic),
        ] {
            assert_eq!(class(name), Some(Some(want)), "{name}");
        }
        // Insulation is the one with nothing to say: dull, and of its own colour.
        let i = m.materials.get("Insulation").map(|x| (Appearance::default().surface("Insulation", x), x.color)).unwrap();
        assert_eq!((i.0.class, i.0.color, i.0.metalness, i.0.transmission), (None, i.1, 0.0, 0.0));
    }
}
