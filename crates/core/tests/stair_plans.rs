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
    fn a_section_cuts_a_stairs_headroom_only_where_it_is_shown() {
        let mut s = Session::new();
        let mut run = |command: &str, params: Value| s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"));
        let stair = run("stair", json!({"start": [0, 0], "angle": 0, "type": "Monolithic 150mm"}))["id"].as_u64().unwrap();
        let section = run("section", json!({"start": [1000, -3000], "end": [1000, 3000]}))["id"].as_u64().unwrap();
        // How high what the section draws of the stair reaches.
        let top = |s: &Session| {
            let d = render::section(&s.model, section, render::section_fit(&s.model, section, 800, 600));
            lines(&d, stair).iter().flat_map(|l| [l[1], l[3]]).fold(f64::NEG_INFINITY, f64::max)
        };
        let hidden = top(&s);
        assert!(hidden.is_finite(), "the stair is cut");
        s.execute("graphics", &json!({"view": section, "show": ["stairheadroom"]})).unwrap();
        let shown = top(&s);
        assert!(shown > hidden + 1000.0, "{hidden} hidden, {shown} shown");
    }
}
