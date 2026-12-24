//! A plan's openings in its walls, through the same commands used by the CLI and MCP.
#[cfg(test)]
mod tests {
    use bimcraft_core::engine::Session;
    use bimcraft_core::render::{Prim, View, draw};
    use serde_json::{Value, json};

    fn run(s: &mut Session, command: &str, params: Value) -> Value {
        s.execute(command, &params).unwrap_or_else(|e| panic!("{command} {params}: {e}"))
    }

    #[test]
    fn a_plan_shows_an_opening_as_wide_as_its_void() {
        let mut s = Session::new();
        // A door 900 wide whose void is 1000, its one form a leaf well inside the wall.
        run(
            &mut s,
            "family",
            json!({
                "name": "Wide void door",
                "category": "door",
                "operation": "swing",
                "parameters": [{"name": "Width", "value": 900}, {"name": "Height", "value": 2100}],
                "types": {"900": {}},
                "cut": {"width": "Width + 100", "height": "Height"},
                "forms": [{"profile": [["-Width / 2", -20], ["Width / 2", -20], ["Width / 2", 20], ["-Width / 2", 20]], "from": 0, "to": "Height"}]
            }),
        );
        run(&mut s, "wall", json!({"points": [[0, 0], [4000, 0]]}));
        run(&mut s, "door", json!({"at": [2000, 0], "family": "Wide void door", "type": "900"}));
        let level = s.model.levels()[0].0;
        let view = View { angle: 0.0, scale: 0.1, cx: 2000.0, cy: 0.0, width: 600, height: 300 };
        // The stretches of the wall's two faces, 100 either side of its axis; long enough to be no end of a leaf.
        let mut faces = Vec::new();
        for p in &draw(&s.model, level, view).prims {
            let Prim::Line { pts, closed, .. } = p else { continue };
            let back = pts.last().zip(pts.first()).filter(|_| *closed).map(|(a, b)| (*a, *b));
            for (a, b) in pts.windows(2).map(|w| (w[0], w[1])).chain(back) {
                let (a, b) = (view.mm(a), view.mm(b));
                if (a.1.abs() - 100.0).abs() < 1.0 && (a.1 - b.1).abs() < 1.0 && (a.0 - b.0).abs() > 200.0 {
                    faces.push((a.0.min(b.0), a.0.max(b.0)));
                }
            }
        }
        // They stop at the void's jambs, 1500 and 2500, not the width's 1550 and 2450.
        assert!(faces.iter().all(|&(from, to)| to < 1501.0 || from > 2499.0), "{faces:?}");
        assert!(faces.iter().any(|&(_, to)| (to - 1500.0).abs() < 1.0), "{faces:?}");
        assert!(faces.iter().any(|&(from, _)| (from - 2500.0).abs() < 1.0), "{faces:?}");
    }
}
