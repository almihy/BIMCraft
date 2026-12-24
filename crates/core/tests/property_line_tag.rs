//! A property line's name and area on plans: lettered by a tag on it, as Revit's Property Line Tag, and never by the view.
#[cfg(test)]
mod tests {
    use bimcraft_core::engine::Session;
    use bimcraft_core::render::{self, Drawing, Part};
    use serde_json::{Value, json};

    fn run(s: &mut Session, command: &str, params: Value) -> Value {
        s.execute(command, &params).unwrap_or_else(|e| panic!("{command}: {e}"))
    }

    /// How many pieces of lettering in `d` are element `id`'s.
    fn letters(d: &Drawing, id: u64) -> usize {
        d.owners.iter().zip(&d.parts).filter(|(owner, part)| **owner == Some(id) && **part == Part::Text).count()
    }

    #[test]
    fn a_plan_letters_a_property_line_only_by_its_tag() {
        let mut s = Session::new();
        let made = run(&mut s, "property_line", json!({"name": "Plot 7", "points": [[0, 0], [6000, 0], [6000, 4000], [0, 4000]]}));
        let plot = made["id"].as_u64().unwrap();
        let level = s.model.levels()[0].0;
        let view = render::View { angle: 0.0, cx: 3000.0, cy: 2000.0, scale: 0.05, width: 400, height: 300 };
        let plan = render::draw(&s.model, level, view);
        assert!(plan.owners.contains(&Some(plot)), "the boundary is drawn");
        assert_eq!(letters(&plan, plot), 0, "and no words with it");

        // Its tag letters both, the name over the area.
        let tag = run(&mut s, "tag", json!({"ids": [plot]}))["ids"][0].as_u64().unwrap();
        let text = |s: &mut Session| run(s, "elements", json!({"category": "tag"}))["elements"][0]["text"].clone();
        let said = text(&mut s);
        let lines: Vec<&str> = said.as_str().unwrap().lines().collect();
        assert_eq!(lines.len(), 2, "{said}");
        assert_eq!(lines[0], "Plot 7");
        assert!(lines[1].starts_with("24.00 "), "{said}");
        let both = render::draw(&s.model, level, view);
        assert_eq!(letters(&both, plot), 0);

        // One that names a field letters that alone.
        run(&mut s, "delete", json!({"ids": [tag]}));
        let named = run(&mut s, "tag", json!({"ids": [plot], "label": "Name"}))["ids"][0].as_u64().unwrap();
        assert_eq!(text(&mut s), json!("Plot 7"));
        let one = render::draw(&s.model, level, view);
        assert!(letters(&both, tag) > letters(&one, named) && letters(&one, named) > 0);
    }
}
