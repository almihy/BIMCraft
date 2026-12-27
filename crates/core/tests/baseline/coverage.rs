//! That the projects of today's engine, and those of BIMCraft's own that hold what ours had not, hold everything a project can:
//! every kind of element, every kind of library entry, and every field of the types below, but those `unfilled.txt` lists. They
//! are asked as this engine reads and writes them. A new kind stops this file compiling; a new field fails.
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
    Level(_), Grid(_), RefPlane(_), Wall(_), Floor(_), Ceiling(_), Shaft(_), Mass(_), Door(_), Window(_), Room(_), RoomSeparator(_),
    Dimension(_), Dimension3D(_), Tag(_), Section(_), Elevation(_), Sheet(_), Viewport(_), Column(_), StructuralColumn(_),
    Footing(_), Beam(_), StripFooting(_), Pipe(_), Duct(_), Conduit(_), CableTray(_), Wire(_), DownConductor(_),
    GroundConductor(_), Cable(_), Rebar(_), Component(_), Stair(_), Ramp(_), Railing(_), Roof(_), Text(_), DetailLine(_),
    FilledRegion(_), DetailGroup(_), RepeatingDetail(_), Spot(_), Schedule(_), View3D(_), PlanView(_), Link(_), PointCloud(_),
    CadImport(_), Image(_), Site(_), PropertyLine(_), Toposolid(_), SubDivision(_), CurtainPanel(_), Mullion(_),
    CurtainGrid(_), WallOpening(_), Circuit(_), PanelSchedule(_), ProjectInfo(_),
});
kinds!(ENTRIES entry_kind Kind {
    Type(_), Material, Picture, Cloud, Cad, Image, Family, Parameter, ViewFilter, ViewTemplate, Phase, PhaseFilter, OptionSet,
    DesignOption, FamilyType, FamilyParameter, LinePattern, LineStyle, FillPattern, FilledRegionType, DetailGroup, TextType,
    ReinforcementPreset, DimensionType, SpotCoordinateType, Voltage, DistributionSystem, WireType, TitleBlock, Dictionary,
    Location, CoordinatePoint, PrintSet, PublishSet,
});

/// The projects of BIMCraft's own release 0.12.0, which hold the kinds it brought: a reference plane, a circuit and its panel's
/// schedule, the project's information, a room type.
const THEIRS: [&str; 5] = ["building", "documents", "own", "services", "site"];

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
    let saved = SCENES.iter().map(|n| format!("today-{n}")).chain(THEIRS.iter().map(|n| format!("upstream-20-{n}")));
    let texts: Vec<String> = saved.map(|n| text_of(&dir().join(format!("saved/{n}.bimcraft.gz")))).collect();
    let (mut elements, mut entries) = (BTreeSet::new(), BTreeSet::new());
    let mut types: BTreeSet<String> = BTreeSet::new();
    let mut files: Vec<Value> = Vec::new();
    for t in &texts {
        let (m, _) = m::Model::read(t).unwrap();
        files.push(serde_json::from_str(&m.to_json().unwrap()).unwrap());
        elements.extend(m.elements.values().map(element_kind));
        entries.extend(m.library.entries().map(|(_, e)| entry_kind(&e.kind)));
        types.extend(m.library.entries().filter(|(_, e)| matches!(e.kind, Kind::Type(_))).map(|(_, e)| e.kind.to_string()));
    }
    assert_eq!(types.len(), 24, "the categories of types: {types:?}");

    let mut unfilled: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (name, all, held) in [("the elements", ELEMENTS, &elements), ("the library's entries", ENTRIES, &entries)] {
        let none: Vec<&str> = all.iter().copied().filter(|k| !held.contains(k)).collect();
        if !none.is_empty() {
            unfilled.insert(name.to_string(), none);
        }
    }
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
    use bimcraft_core::{
        coordinates, curtain, electrical, family as fam, ground, hosting, masterplan, panel_schedule, project_info, raster, titleblock,
    };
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
        "curtainpanel" curtain::Panel, "mullion" curtain::Mullion, "curtaingrid" curtain::GridLine, "wallopening" m::WallOpening,
        "refplane" hosting::ReferencePlane, "circuit" electrical::Circuit, "panelschedule" panel_schedule::PanelSchedule,
        "project" project_info::ProjectInfo,
    }
    ask("a project", fields::<m::Model>(), "", None);
    ask("the coordinates", fields::<coordinates::Coordinates>(), "coordinates", None);
    ask("a room type", fields::<m::RoomType>(), "types/room/*", None);
    ask("a wall type", fields::<m::WallType>(), "types/wall/*", None);
    ask("a layer", fields::<m::Layer>(), "types/wall/*/layers/*", None);
    ask("a material", fields::<m::Material>(), "materials/*", None);
    ask("a view's graphics", fields::<bimcraft_core::graphics::Graphics>(), "elements/*/graphics", None);
    ask("a view template", fields::<bimcraft_core::graphics::ViewTemplate>(), "view_templates/*", None);
    ask("a family", fields::<fam::Family>(), "families/*", None);
    ask("a family's form", fields::<fam::Form>(), "families/*/forms/*", None);
    ask("a family's symbol", fields::<fam::Symbol>(), "families/*/symbols/*", None);
    ask("a family's parameter", fields::<fam::Parameter>(), "families/*/parameters/*", None);
    ask("a family's nested part", fields::<fam::NestedInstance>(), "families/*/nested_instances/*", None);
    ask("a family's dimension", fields::<fam::FamilyDimension>(), "families/*/dimensions/*", None);
    ask("a family's plane", fields::<fam::RefPlane>(), "families/*/planes/*", None);
    ask("a family's sweep in space", fields::<fam::Path3d>(), "families/*/forms/*/path3d", None);
    ask("an image", fields::<raster::ImageType>(), "image_types/*", None);
    ask("a title block", fields::<titleblock::TitleBlock>(), "title_blocks/*", None);
    // Beside them, the reason of what no fixture is to hold, in lines of its own at the head of the file.
    let now: String = unfilled.iter().map(|(k, f)| format!("{k}: {}\n", f.join(", "))).collect();
    let file = dir().join("unfilled.txt");
    let was = std::fs::read_to_string(&file).unwrap().replace('\r', "");
    let (said, listed): (Vec<&str>, Vec<&str>) = was.lines().partition(|l| l.starts_with('#'));
    let whole = |lines: Vec<&str>| lines.iter().map(|l| format!("{l}\n")).collect::<String>();
    let (said, listed) = (whole(said), whole(listed));
    if blessing() {
        std::fs::write(&file, said + &now).unwrap();
        return;
    }
    assert_eq!(listed, now, "fields no fixture fills, against unfilled.txt");
}
