//! That the projects of today's engine hold everything a project can: every kind of element, every kind of library entry, and
//! every field of the types below but those `unfilled.txt` lists. A new kind stops this file compiling; a new field fails.
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use bimcraft_core::library::Kind;
use bimcraft_core::model::{self as m, Element};
use serde::de::{Deserialize, DeserializeOwned, Deserializer, Error, Visitor};
use serde_json::Value;

use crate::saved::text_of;
use crate::scene::{SCENES, blessing, dir};

/// `KINDS`, the enum's variants, and `kind`, a match on them: a variant missing from the list doesn't compile.
macro_rules! kinds {
    ($all:ident $of:ident $t:ty { $($v:ident $(($x:tt))?),* $(,)? }) => {
        const $all: &[&str] = &[$(stringify!($v)),*];
        fn $of(x: &$t) -> &'static str {
            type T = $t;
            match x { $(T::$v $(($x))? => stringify!($v)),* }
        }
    };
}

kinds!(ELEMENTS element_kind Element {
    Level(_), Grid(_), Wall(_), Floor(_), Ceiling(_), Shaft(_), Mass(_), Door(_), Window(_), Room(_), RoomSeparator(_),
    Dimension(_), Dimension3D(_), Tag(_), Section(_), Elevation(_), Sheet(_), Viewport(_), Column(_), StructuralColumn(_),
    Footing(_), Beam(_), StripFooting(_), Pipe(_), Duct(_), Conduit(_), CableTray(_), Wire(_), DownConductor(_),
    GroundConductor(_), Cable(_), Rebar(_), Component(_), Stair(_), Ramp(_), Railing(_), Roof(_), Text(_), DetailLine(_),
    FilledRegion(_), DetailGroup(_), RepeatingDetail(_), Spot(_), Schedule(_), View3D(_), PlanView(_), Link(_), PointCloud(_),
    CadImport(_), Image(_), Site(_), PropertyLine(_), Toposolid(_), SubDivision(_), SurveyPoint(_), ProjectBasePoint(_),
    CurtainPanel(_), Mullion(_), CurtainGrid(_), WallOpening(_),
});
kinds!(ENTRIES entry_kind Kind {
    Type(_), Material, Picture, Cloud, Cad, Image, Family, Parameter, ViewFilter, ViewTemplate, Phase, PhaseFilter, OptionSet,
    DesignOption, FamilyType, FamilyParameter, LinePattern, LineStyle, FillPattern, FilledRegionType, DetailGroup, TextType,
    ReinforcementPreset, DimensionType, Voltage, DistributionSystem, WireType, TitleBlock,
});

/// The fields of a struct as serde names them, asked of its `Deserialize`.
struct Fields(&'static [&'static str]);
#[derive(Debug)]
struct Told(&'static [&'static str]);
impl fmt::Display for Told {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.0)
    }
}
impl std::error::Error for Told {}
impl Error for Told {
    fn custom<T: fmt::Display>(_: T) -> Told {
        Told(&[])
    }
}
impl<'de> Deserializer<'de> for Fields {
    type Error = Told;
    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Told> {
        Err(Told(self.0))
    }
    fn deserialize_struct<V: Visitor<'de>>(self, _: &'static str, fields: &'static [&'static str], _: V) -> Result<V::Value, Told> {
        Err(Told(fields))
    }
    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit unit_struct newtype_struct
        seq tuple tuple_struct map enum identifier ignored_any
    }
}

fn fields<T: DeserializeOwned>() -> &'static [&'static str] {
    match <T as Deserialize>::deserialize(Fields(&[])) {
        Err(Told(f)) if !f.is_empty() => f,
        _ => panic!("{} has no fields to read", std::any::type_name::<T>()),
    }
}

/// Every value at `path` of `v`: a key, or `*` for each value of a map or a list.
fn at<'a>(v: &'a Value, path: &[&str], out: &mut Vec<&'a Value>) {
    let Some((first, rest)) = path.split_first() else {
        out.push(v);
        return;
    };
    match (v, *first) {
        (Value::Object(o), "*") => o.values().for_each(|x| at(x, rest, out)),
        (Value::Array(a), "*") => a.iter().for_each(|x| at(x, rest, out)),
        (Value::Object(o), k) => o.get(k).into_iter().for_each(|x| at(x, rest, out)),
        _ => {}
    }
}

#[test]
fn todays_projects_hold_every_kind_and_every_field() {
    let texts: Vec<String> = SCENES.iter().map(|n| text_of(&dir().join(format!("saved/today-{n}.bimcraft.gz")))).collect();
    let (mut elements, mut entries) = (BTreeSet::new(), BTreeSet::new());
    let mut types: BTreeSet<String> = BTreeSet::new();
    for t in &texts {
        let (m, _) = m::Model::read(t).unwrap();
        elements.extend(m.elements.values().map(element_kind));
        entries.extend(m.library.entries().map(|(_, e)| entry_kind(&e.kind)));
        types.extend(m.library.entries().filter(|(_, e)| matches!(e.kind, Kind::Type(_))).map(|(_, e)| e.kind.to_string()));
    }
    let missing: Vec<&&str> = ELEMENTS.iter().filter(|k| !elements.contains(*k)).chain(ENTRIES.iter().filter(|k| !entries.contains(*k))).collect();
    assert!(missing.is_empty(), "no fixture holds: {missing:?}; add them to a scene (README.md)");
    assert_eq!(types.len(), 22, "the categories of types: {types:?}");

    let files: Vec<Value> = texts.iter().map(|t| serde_json::from_str(t).unwrap()).collect();
    let mut unfilled: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    let mut ask = |name: &str, fields: &[&'static str], path: &str, category: Option<&str>| {
        let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let mut found = Vec::new();
        files.iter().for_each(|f| at(f, &parts, &mut found));
        found.retain(|v| category.is_none_or(|c| v["category"] == c));
        let filled = |k: &str| found.iter().any(|v| v.get(k).is_some_and(|x| !x.is_null()));
        let none: Vec<&str> = fields.iter().copied().filter(|k| !filled(k)).collect();
        if !none.is_empty() {
            unfilled.insert(name.to_string(), none);
        }
    };
    macro_rules! elements { ($($c:literal $t:ty),* $(,)?) => { $(ask($c, fields::<$t>(), "elements/*", Some($c));)* } }
    use bimcraft_core::{curtain, family as fam, ground, masterplan, raster, titleblock};
    elements! {
        "level" m::Level, "grid" m::Grid, "wall" m::Wall, "floor" m::Floor, "ceiling" m::Ceiling, "shaft" m::Shaft, "mass" m::Mass,
        "door" m::Opening, "window" m::Opening, "room" m::Room, "roomseparator" m::RoomSeparator, "dimension" m::Dimension,
        "dimension3d" m::Dimension3D, "tag" m::Tag, "section" m::Section, "elevation" m::Section, "sheet" m::Sheet,
        "viewport" m::Viewport, "column" m::Column, "structuralcolumn" m::Column, "footing" m::Column, "beam" m::Run, "pipe" m::Run,
        "duct" m::Run, "rebar" m::Rebar, "component" m::Component, "stair" m::Stair, "ramp" m::Ramp, "railing" m::Railing,
        "roof" m::Roof, "text" m::Note, "line" m::DetailLine, "region" m::FilledRegion, "detailgroup" m::DetailGroup,
        "repeatingdetail" m::RepeatingDetail, "spot" m::Spot, "schedule" m::Schedule, "view3d" m::View3D, "planview" m::PlanView,
        "link" m::Link, "pointcloud" m::PointCloud, "cadimport" m::CadImport, "image" raster::ImageInstance,
        "site" masterplan::Site, "propertyline" masterplan::PropertyLine, "toposolid" m::Floor, "subdivision" ground::SubDivision,
        "surveypoint" ground::BasePoint, "projectbasepoint" ground::BasePoint, "curtainpanel" curtain::Panel,
        "mullion" curtain::Mullion, "curtaingrid" curtain::GridLine, "wallopening" m::WallOpening,
    }
    ask("a project", fields::<m::Model>(), "", None);
    ask("a wall type", fields::<m::WallType>(), "types/wall/*", None);
    ask("a layer", fields::<m::Layer>(), "types/wall/*/layers/*", None);
    ask("a material", fields::<m::Material>(), "materials/*", None);
    ask("a view's graphics", fields::<bimcraft_core::graphics::Graphics>(), "elements/*/graphics", None);
    ask("a view template", fields::<bimcraft_core::graphics::ViewTemplate>(), "view_templates/*", None);
    ask("a family", fields::<fam::Family>(), "families/*", None);
    ask("a family's form", fields::<fam::Form>(), "families/*/forms/*", None);
    ask("a family's symbol", fields::<fam::Symbol>(), "families/*/symbols/*", None);
    ask("a family's parameter", fields::<fam::Parameter>(), "families/*/parameters/*", None);
    ask("a family's nested part", fields::<fam::Nested>(), "families/*/nested/*", None);
    ask("a family's dimension", fields::<fam::Dimension>(), "families/*/dimensions/*", None);
    ask("an image", fields::<raster::ImageType>(), "image_types/*", None);
    ask("a title block", fields::<titleblock::TitleBlock>(), "title_blocks/*", None);
    let now: String = unfilled.iter().map(|(k, f)| format!("{k}: {}\n", f.join(", "))).collect();
    let file = dir().join("unfilled.txt");
    if blessing() {
        std::fs::write(&file, &now).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap().replace('\r', ""), now, "fields no fixture fills, against unfilled.txt");
}
