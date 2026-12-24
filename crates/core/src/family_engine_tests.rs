//! The family engine's own rules, on original families built here (never Autodesk content): an arc that follows its ends, a
//! nested part drawn as Revit made it that follows the values its parent hands it, a nested part's symbols in every view,
//! a traced outline that crosses itself, and a void that cuts every form listed before it that it reaches whatever its `cuts` say.

use serde_json::{Value, json};

use crate::engine::Session;
use crate::family::{Family, Mark, Marked, NestedFamily, SymbolView};
use crate::geom::P2;

fn family(mut v: Value) -> Family {
    bimcraft_model::convert::family::from_ours(&mut v, 1);
    serde_json::from_value(v).unwrap_or_else(|e| panic!("a family that reads: {e}"))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.1
}

/// The points of every line mark `f`'s type `t` draws in `view` at its own values.
fn lines(f: &Family, t: &str, view: SymbolView) -> Vec<Vec<P2>> {
    let v = f.values(t, &Default::default()).unwrap();
    f.marks_view(&v, view, None)
        .unwrap()
        .into_iter()
        .filter_map(|(m, _)| match m {
            Mark::Line(pts) => Some(pts),
            _ => None,
        })
        .collect()
}

/// A door of two types, 762 and 915 wide, whose leaf is 51 thick and hinged on the right jamb: its swing arc is centred on the
/// hinge and starts at the leaf's free corner, which moves with the width; the stored angles are
/// the first type's, as numbers.
fn swinging(first: f64) -> Family {
    let corner = |w: &str| json!([format!("{w} / 2 - 51"), w]);
    family(json!({
        "category": "door",
        "parameters": [{"name": "Width", "kind": "length", "value": first}, {"name": "Height", "kind": "length", "value": 2032}],
        "types": {"0762": {"Width": 762}, "0915": {"Width": 915}},
        "symbols": [{
            "arc": {"centre": ["Width / 2", 0], "radius": "sqrt(Width * Width + 51 * 51)", "from": 94.0, "to": 180,
                    "start": corner("Width"), "end": ["-Width / 2", 0]}
        }]
    }))
}

#[test]
fn a_swing_arc_starts_where_its_leaf_ends_in_every_type() {
    let door = swinging(762.0);
    for (t, w) in [("0762", 762.0), ("0915", 915.0)] {
        let arcs = lines(&door, t, SymbolView::Plan);
        let first = arcs[0][0];
        // The leaf's free corner: 51 in from the hinge's side of the opening, a leaf's width out.
        assert!(near(first.0, w / 2.0 - 51.0) && near(first.1, w), "{t}: the arc starts at the leaf's corner: {first:?}");
        // It turns counter-clockwise (the stored `to` is above `from`) to the shut leaf's end, across the opening.
        let last = arcs[0][arcs[0].len() - 1];
        assert!(last.1.abs() < 0.1 && last.0 < w / 2.0 - 51.0, "{t}: round to the shut leaf's end: {last:?}");
    }
}

#[test]
fn an_arc_with_one_end_only_is_refused_and_one_with_both_is_a_whole_turn_when_they_meet() {
    let mut half = swinging(762.0);
    half.symbols[0].arc.as_mut().unwrap().end = None;
    assert!(half.check(&|_| true).is_err_and(|e| e.contains("both `start` and `end`")), "start without end");
    let round = family(json!({
        "category": "generic", "types": {"A": {}},
        "symbols": [{"arc": {"centre": [0, 0], "radius": 100, "from": 0, "to": 1, "start": [100, 0], "end": [100, 0]}}]
    }));
    let pts = &lines(&round, "A", SymbolView::Plan)[0];
    assert!(pts.len() > 30 && pts[0].dist(pts[pts.len() - 1]) < 1e-6, "a circle: {} points", pts.len());
}

/// A box as twelve triangles turned out, as a snapshot mesh holds it.
fn cuboid(lo: [f64; 3], hi: [f64; 3]) -> Value {
    let p =
        |i: usize| [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }];
    let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let mut tris = Vec::new();
    for [a, b, c, d] in quads {
        tris.push(json!([p(a), p(b), p(c)]));
        tris.push(json!([p(a), p(c), p(d)]));
    }
    json!(tris)
}

/// `f` holding `inner` as its nested family `name`, as a project's family holds what its parts name.
fn holding(mut f: Family, name: &str, inner: Family) -> Family {
    f.nested = vec![NestedFamily { name: name.into(), family: inner, ..Default::default() }];
    f
}

/// The box a family's type builds to, its nested parts' among it: its least and most corner.
fn extent(f: &Family, t: &str) -> ([f64; 3], [f64; 3]) {
    let v = f.values(t, &Default::default()).unwrap();
    let pieces = f.pieces(&v).unwrap();
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for p in pieces.iter().flat_map(|p| p.tris.iter().flatten()) {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

/// A post whose Revit result for its one type stands 1000 tall and 100 across, and whose definition, which didn't match it (its
/// check failed), stands `Height` tall and 120 across.
fn post() -> Family {
    family(json!({
        "category": "generic",
        "parameters": [{"name": "Height", "kind": "length", "value": 1000}],
        "types": {"Standard": {}},
        "forms": [
            {"mesh": cuboid([0.0, 0.0, 0.0], [100.0, 100.0, 1000.0]), "snapshot": true},
            {"profile": [[0, 0], [120, 0], [120, 120], [0, 120]], "from": 0, "to": "Height"}
        ],
        "check": {"Standard": {"matched": false, "reason": "its shape is off"}}
    }))
}

fn holder(given: Value) -> Family {
    let f = family(json!({
        "category": "furniture", "types": {"Standard": {}},
        "nested": [{"family": "Sample Post", "type": "Standard", "at": [0, 0, 0], "params": given}]
    }));
    holding(f, "Sample Post", post())
}

#[test]
fn a_nested_part_drawn_as_revit_made_it_follows_the_parameters_its_parent_gives() {
    // The parent hands it its own value: Revit's result stands, 100 across.
    let (_, hi) = extent(&holder(json!({"Height": 1000})), "Standard");
    assert!(near(hi[2], 1000.0) && near(hi[0], 100.0), "Revit's result at its own values: {hi:?}");
    let (_, hi) = extent(&holder(json!({})), "Standard");
    assert!(near(hi[0], 100.0), "handed nothing it is Revit's: {hi:?}");
    // The parent hands it another: Revit regenerates it, so its definition draws it, 900 tall and 120 across.
    let (_, hi) = extent(&holder(json!({"Height": 900})), "Standard");
    assert!((hi[2] - 900.0).abs() < 1.0 && near(hi[0], 120.0), "its definition at what the parent hands it: {hi:?}");
}

/// A leg whose own symbols are a line in its side view, (y, z) from (0, 0) up to (0, 500), and one in its plan.
fn leg() -> Family {
    family(json!({
        "category": "generic", "types": {"Standard": {}},
        "symbols": [
            {"line": [[0, 0], [0, 500]], "view": "side"},
            {"line": [[0, 0], [100, 50]]}
        ]
    }))
}

fn points(marks: &[Marked]) -> Vec<P2> {
    marks
        .iter()
        .flat_map(|(m, _)| match m {
            Mark::Line(p) => p.clone(),
            _ => Vec::new(),
        })
        .collect()
}

#[test]
fn a_nested_parts_side_symbols_draw_in_the_parents_side_view() {
    let parent = |extra: Value| {
        let mut n = json!({"family": "Sample Leg", "type": "Standard", "at": [1000, 200, 0]});
        n.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        holding(family(json!({"category": "furniture", "types": {"Standard": {}}, "nested": [n]})), "Sample Leg", leg())
    };
    let marks = |f: &Family, view| {
        let v = f.values("Standard", &Default::default()).unwrap();
        points(&f.marks_view(&v, view, None).unwrap())
    };
    let f = parent(json!({}));
    // Its side view is (y, z): the leg's line, up from where it stands (y 200).
    let side = marks(&f, SymbolView::Side);
    assert!(
        side.iter().any(|p| near(p.0, 200.0) && near(p.1, 0.0)) && side.iter().any(|p| near(p.0, 200.0) && near(p.1, 500.0)),
        "{side:?}"
    );
    // Its plan has the leg's plan line and not its side one; its front has neither.
    let plan = marks(&f, SymbolView::Plan);
    assert!(plan.iter().any(|p| near(p.0, 1100.0) && near(p.1, 250.0)) && !plan.iter().any(|p| near(p.1, 700.0)), "{plan:?}");
    assert!(marks(&f, SymbolView::Front).is_empty(), "nothing of the leg faces the front");
    // Turned a quarter about z, the leg's side faces the parent's front, and its plan stays in plan.
    let turned = parent(json!({"rotation": 90}));
    assert!(marks(&turned, SymbolView::Side).is_empty());
    let front = marks(&turned, SymbolView::Front);
    assert!(front.iter().any(|p| near(p.0, 1000.0) && near(p.1, 500.0)), "its side line faces the front: {front:?}");
    // Its Visibility Settings leave the side view out.
    let hidden = parent(json!({"show": {"side": false}}));
    assert!(marks(&hidden, SymbolView::Side).is_empty());
}

#[test]
fn a_nested_part_turned_onto_a_face_draws_its_plan_symbols_in_the_parents_front_view() {
    // Its x along the parent's x, its y up, its z (the way its plan looks) toward the parent's -y: stood on a wall's face.
    let f = family(json!({
        "category": "furniture", "types": {"Standard": {}},
        "nested": [{"family": "Sample Leg", "type": "Standard", "at": [1000, 0, 300], "axes": [[1, 0, 0], [0, 0, 1], [0, -1, 0]]}]
    }));
    let f = holding(f, "Sample Leg", leg());
    let v = f.values("Standard", &Default::default()).unwrap();
    let front = points(&f.marks_view(&v, SymbolView::Front, None).unwrap());
    // The leg's plan line, (0, 0) to (100, 50), in the parent's (x, z): from (1000, 300) to (1100, 350).
    assert!(
        front.iter().any(|p| near(p.0, 1000.0) && near(p.1, 300.0)) && front.iter().any(|p| near(p.0, 1100.0) && near(p.1, 350.0)),
        "{front:?}"
    );
    // Nothing of it looks down, so the parent's plan has none of its plan symbols.
    assert!(points(&f.marks_view(&v, SymbolView::Plan, None).unwrap()).is_empty());
}

#[test]
fn a_traced_outline_that_crosses_itself_is_drawn_as_the_hull() {
    let bar = |outline: Value| {
        family(json!({
            "category": "generic", "types": {"Standard": {}},
            "forms": [{"mesh": cuboid([0.0, 0.0, 0.0], [100.0, 40.0, 10.0]), "outline": outline}]
        }))
    };
    let outline = |f: &Family| {
        let v = f.values("Standard", &Default::default()).unwrap();
        f.pieces(&v).unwrap()[0].outline.clone()
    };
    // A bow tie: its edges cross.
    let tie = outline(&bar(json!([[0, 0], [100, 40], [100, 0], [0, 40]])));
    assert_eq!(tie.len(), 4, "the hull of the box: its four corners: {tie:?}");
    assert!(tie.iter().all(|p| (near(p.0, 0.0) || near(p.0, 100.0)) && (near(p.1, 0.0) || near(p.1, 40.0))), "{tie:?}");
    // A ring that backtracks along itself touches itself too.
    assert_eq!(outline(&bar(json!([[0, 0], [100, 40], [0, 0], [100, 0], [100, 40]]))).len(), 4);
    // An L that doesn't cross itself stays as traced.
    let l = outline(&bar(json!([[0, 0], [100, 0], [100, 20], [50, 20], [50, 40], [0, 40]])));
    assert_eq!(l.len(), 6, "a traced L: {l:?}");
}

/// The volume of every piece `f`'s type `Standard` builds to, in the order they are built.
fn volumes(f: &Family) -> Vec<f64> {
    let v = f.values("Standard", &Default::default()).unwrap();
    f.pieces(&v)
        .unwrap()
        .iter()
        .map(|p| p.tris.iter().map(|[a, b, c]| crate::geom::v3::dot(*a, crate::geom::v3::cross(*b, *c))).sum::<f64>() / 6.0)
        .collect()
}

#[test]
fn a_void_cuts_every_form_listed_before_it_that_it_reaches_whatever_its_cuts_say() {
    let boxed = |x0: f64, x1: f64, source: &str| json!({"profile": [[x0, 0], [x1, 0], [x1, 100], [x0, 100]], "from": 0, "to": 100, "source": source});
    // A void through the right half of A (x 0 to 100) and the left half of B (x 200 to 300): 50 x 100 x 100 of each.
    let hole = |cuts: Value, listed: &str| {
        let void = json!({"profile": [[50, -10], [250, -10], [250, 110], [50, 110]], "from": -10, "to": 110, "void": true, "cuts": cuts});
        let mut forms = vec![boxed(0.0, 100.0, "1"), boxed(200.0, 300.0, "2")];
        if listed == "first" {
            forms.insert(0, void);
        } else {
            forms.push(void);
        }
        family(json!({"category": "generic", "types": {"Standard": {}}, "forms": forms}))
    };
    let whole = 100.0 * 100.0 * 100.0;
    let none = |f: Family| {
        let mut f = f;
        for form in &mut f.forms {
            (form.cuts, form.revit_cuts) = (None, None);
        }
        f
    };
    // Revit's `cuts` is kept but limits nothing: its lists leave out forms its void cuts, name none for one that does and name
    // solids made after the void. A void cuts every solid listed before it that it reaches, whatever `cuts` says.
    for cuts in [json!(["1"]), json!(["2", "1"]), json!([])] {
        let v = volumes(&hole(cuts.clone(), "last"));
        assert!((v[0] - whole / 2.0).abs() < 1.0 && (v[1] - whole / 2.0).abs() < 1.0, "cuts {cuts}: it cuts both forms it reaches: {v:?}");
        let v = volumes(&hole(cuts.clone(), "first"));
        assert!((v[0] - whole).abs() < 1.0 && (v[1] - whole).abs() < 1.0, "cuts {cuts}: listed before them it cuts none: {v:?}");
    }
    let v = volumes(&none(hole(json!(["1"]), "last")));
    assert!((v[0] - whole / 2.0).abs() < 1.0 && (v[1] - whole / 2.0).abs() < 1.0, "both cut where `cuts` is absent: {v:?}");
    // `cuts` is a void's.
    let mut solid = hole(json!(["1"]), "last");
    solid.forms[0].cuts = Some(crate::family::Cuts::Forms);
    assert!(solid.check(&|_| true).is_err_and(|e| e.contains("`cuts`")));
}

#[test]
fn a_family_that_follows_ends_or_names_what_a_void_cuts_reads_back_as_it_was() {
    let reads_back = |definition: Value| {
        let mut s = Session::new();
        s.execute("family", &definition).unwrap_or_else(|e| panic!("family {definition}: {e}"));
        let (m, left_out) = crate::model::Model::read(&s.model.to_json().unwrap()).unwrap();
        assert!(left_out.is_empty(), "{left_out:?}");
        let name = definition["name"].as_str().unwrap();
        assert_eq!(m.families[name], s.model.families[name], "{definition}");
    };
    let rect = |x1: f64| json!([[0, 0], [x1, 0], [x1, 100], [0, 100]]);
    let plain = json!({"name": "Sample Plain", "category": "generic", "types": {"A": {}},
                       "forms": [{"profile": rect(100.0), "from": 0, "to": 100}]});
    let sourced = json!({"name": "Sample Sourced", "category": "generic", "types": {"A": {}},
                         "forms": [{"profile": rect(100.0), "from": 0, "to": 100, "source": "7"}]});
    let cutting = json!({"name": "Sample Cutting", "category": "generic", "types": {"A": {}},
                         "forms": [{"profile": rect(100.0), "from": 0, "to": 100}, {"profile": rect(50.0), "from": 0, "to": 50, "void": true, "cuts": []}]});
    let arc = json!({"name": "Sample Arc", "category": "generic", "types": {"A": {}},
                     "symbols": [{"arc": {"centre": [0, 0], "radius": 100, "from": 0, "to": 90, "start": [100, 0], "end": [0, 100]}}]});
    for definition in [plain, sourced, cutting, arc] {
        reads_back(definition);
    }
}

/// What the `family` command refuses of a family that would break its limits: a check's opening, a family nesting itself.
#[test]
fn the_family_command_refuses_a_checks_unusable_opening_and_a_family_that_nests_itself() {
    let mut s = Session::new();
    let e = s
        .execute(
            "family",
            &json!({"name": "Odd Door", "category": "door", "types": {"900": {}},
                    "parameters": [{"name": "Width", "kind": "length", "value": 900}, {"name": "Height", "kind": "length", "value": 2100}],
                    "check": {"900": {"matched": false, "opening": [-5, 2100, 0]}}}),
        )
        .unwrap_err();
    assert!(e.contains("opening isn't a usable size"), "{e}");
    assert!(!s.model.families.contains_key("Odd Door"));
    let e = s
        .execute("family", &json!({"name": "Loop", "category": "generic", "types": {"A": {}}, "nested": [{"family": "Loop", "type": "A"}]}))
        .unwrap_err();
    assert!(e.contains("nests itself"), "{e}");
    assert!(!s.model.families.contains_key("Loop"));
}

/// A traced outline that crosses itself is cleared as the family is loaded, not tested at every draw.
#[test]
fn a_mesh_forms_outline_that_crosses_itself_is_cleared_as_the_family_loads() {
    let tri = json!([[0, 0, 0], [100, 0, 0], [0, 100, 100]]);
    let ring = |swap: bool| {
        let n = 3000;
        let mut r: Vec<[f64; 2]> =
            (0..n).map(|k| (k as f64 * std::f64::consts::TAU / n as f64).sin_cos()).map(|(s, c)| [500.0 * c, 500.0 * s]).collect();
        if swap {
            r.swap(1000, 1001);
        }
        r
    };
    let mut s = Session::new();
    for (name, swap) in [("Crossing", true), ("Clean", false)] {
        s.execute(
            "family",
            &json!({"name": name, "category": "generic", "types": {"A": {}}, "forms": [{"mesh": [tri], "outline": ring(swap)}]}),
        )
        .unwrap();
    }
    assert!(s.model.families["Crossing"].forms[0].outline.is_empty());
    assert_eq!(s.model.families["Clean"].forms[0].outline.len(), 3000);
}
