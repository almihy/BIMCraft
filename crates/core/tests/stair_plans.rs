//! Stairs in plan and in section: a saved one drawn where it was, and its headroom cut only where a view shows it.
#[cfg(test)]
mod tests {
    use std::io::Read;

    use bimcraft_core::engine::Session;
    use bimcraft_core::model::{Element, Id, Model};
    use bimcraft_core::prim::{Part, Prim};
    use bimcraft_core::render::{self, Drawing};
    use serde_json::{Value, json};

    /// The lines (no lettering, no fill) element `id` is drawn with, each by its two ends in the model, mm.
    fn lines(d: &Drawing, id: Id) -> Vec<[f64; 4]> {
        let mine = d.prims.iter().zip(&d.owners).zip(&d.parts).filter(|((_, o), p)| **o == Some(id) && **p != Part::Text);
        mine.filter_map(|((p, _), _)| match p {
            Prim::Line { pts, .. } => {
                let (a, b) = (d.view.mm(*pts.first()?), d.view.mm(*pts.last()?));
                Some([a.0, a.1, b.0, b.1])
            }
            _ => None,
        })
        .collect()
    }

    /// Whether two lines have the same ends, whichever is first, to what the record was rounded to.
    fn same(a: &[f64; 4], b: &[f64; 4]) -> bool {
        let near = |b: [f64; 4]| a.iter().zip(b).all(|(p, q)| (p - q).abs() <= 0.11);
        near(*b) || near([b[2], b[3], b[0], b[1]])
    }

    #[test]
    fn a_stair_of_flights_is_cut_in_plan_where_it_was() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/baseline");
        let record: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("figures-extra.json")).unwrap()).unwrap();
        let mut of_flights = 0;
        for (project, stairs) in record["stairs"].as_object().unwrap() {
            let file = std::fs::File::open(dir.join(format!("saved/{project}.bimcraft.gz"))).unwrap();
            let mut text = String::new();
            flate2::read::GzDecoder::new(file).read_to_string(&mut text).unwrap();
            let (m, _) = Model::read(&text).unwrap();
            let named = |e: &Element| match e {
                Element::Level(l) => Some(l.name.clone()),
                Element::PlanView(v) => Some(format!("view {}", v.name)),
                _ => None,
            };
            let plans: Vec<(String, Drawing)> =
                m.elements.iter().filter_map(|(&id, e)| Some((named(e)?, render::plan(&m, id, 2000, 1500)))).collect();
            for (&id, e) in m.elements.iter() {
                let Element::Stair(st) = e else { continue };
                of_flights += usize::from(!st.flights.is_empty());
                let was = &stairs[m.elements.guid(id).unwrap().to_string()]["plans"];
                for (name, d) in &plans {
                    let mut now = lines(d, id);
                    let then: Vec<[f64; 4]> = was.get(name).map_or_else(Vec::new, |l| serde_json::from_value(l.clone()).unwrap());
                    assert_eq!(now.len(), then.len(), "{project}, stair {id}, plan {name}");
                    for line in &then {
                        let at = now.iter().position(|l| same(l, line));
                        let at = at.unwrap_or_else(|| panic!("{project}, stair {id}, plan {name}: {line:?} is not among {now:?}"));
                        now.swap_remove(at);
                    }
                }
            }
        }
        assert!(of_flights > 0, "a stair by component among them");
    }

    #[test]
    fn a_plain_stair_passing_a_level_is_full_under_the_cut_dashed_over_it_and_marked_both_ways() {
        let mut s = Session::new();
        let mut run = |command: &str, params: Value| s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
        run("level", json!({"elevation": -3500, "name": "B1"}));
        let stair = run("stair", json!({"start": [0, 0], "angle": 0, "level": "B1", "top_level": "Level 2"}))["id"].as_u64().unwrap();
        let level = s.model.levels().into_iter().find(|(_, l)| l.name == "Level 1").unwrap().0;
        let d = render::plan(&s.model, level, 2000, 1500);
        // How far along the stair each riser lies, full and dashed; and which way each head of its walk lines points.
        let (mut full, mut dashed, mut heads) = (Vec::new(), Vec::new(), Vec::new());
        for ((p, owner), part) in d.prims.iter().zip(&d.owners).zip(&d.parts) {
            if *owner != Some(stair) || *part == Part::Text {
                continue;
            }
            match p {
                Prim::Line { pts, dash, .. } if pts.len() == 2 => {
                    let (a, b) = (d.view.mm(pts[0]), d.view.mm(pts[1]));
                    if (a.0 - b.0).abs() < 1.0 && (a.1 - b.1).abs() > 500.0 {
                        let risers = if dash.is_some() { &mut dashed } else { &mut full };
                        risers.push(a.0);
                    }
                }
                Prim::Fill { rings, .. } if rings.len() == 1 && rings[0].len() == 3 => heads.push(rings[0][0].0 > rings[0][1].0),
                _ => {}
            }
        }
        assert!(!full.is_empty() && !dashed.is_empty(), "{full:?} full, {dashed:?} dashed");
        assert!(full.iter().all(|x| dashed.iter().all(|y| x < y)), "{full:?} full, {dashed:?} dashed");
        heads.sort_unstable();
        assert_eq!(heads, [false, true], "one DN, one UP");
    }

    #[test]
    fn a_section_cuts_a_stairs_headroom_only_where_it_is_shown() {
        let mut s = Session::new();
        let mut run = |command: &str, params: Value| s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
        let stair = run("stair", json!({"start": [0, 0], "angle": 0, "type": "Monolithic 150mm"}))["id"].as_u64().unwrap();
        let section = run("section", json!({"start": [1000, -3000], "end": [1000, 3000]}))["id"].as_u64().unwrap();
        // How high what the section draws of the stair reaches.
        let top = |s: &Session| {
            let d = render::section(&s.model, section, render::section_fit(&s.model, section, 800, 600));
            let mine = d.prims.iter().zip(&d.owners).filter(|(_, o)| **o == Some(stair));
            let points = mine.flat_map(|(p, _)| if let Prim::Line { pts, .. } = p { pts.clone() } else { Vec::new() });
            points.map(|p| d.view.mm(p).1).fold(f64::NEG_INFINITY, f64::max)
        };
        let hidden = top(&s);
        assert!(hidden.is_finite(), "the stair is cut");
        s.execute("graphics", &json!({"view": section, "show": ["stairheadroom"]})).unwrap();
        let shown = top(&s);
        assert!(shown > hidden + 1000.0, "{hidden} hidden, {shown} shown");
    }
}
