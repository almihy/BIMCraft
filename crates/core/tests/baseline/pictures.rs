//! A plan, a ceiling plan, a section, 3D views and sheets of the saved projects, against the pictures kept (`pictures/`).
use bimcraft_core::engine::Session;
use bimcraft_core::model::Model;
use serde_json::{Value, json};

use crate::saved::text_of;
use crate::scene::{blessing, dir};

/// A pixel is another when a channel is more than this apart (of 255), and a picture when more than this share of them are:
/// room for an edge's shade, none for a line that moved.
const SHADE: u8 = 24;
const SHARE: f64 = 0.0005;

fn pixels(png: &[u8]) -> (u32, u32, Vec<u8>) {
    let i = image::load_from_memory(png).unwrap().to_rgba8();
    (i.width(), i.height(), i.into_raw())
}

#[test]
fn views_look_as_they_did() {
    let views: [(&str, &str, Value); 10] = [
        ("building", "building-plan", json!({"view": "Level 1", "width": 1400, "height": 900})),
        ("building", "building-ceiling", json!({"view": "Level 1", "ceiling": true, "width": 1000, "height": 640})),
        ("building", "building-3d", json!({"view": "{3D}", "width": 1400, "height": 900})),
        ("site", "site-plan", json!({"view": "Level 1", "width": 1200, "height": 1000})),
        ("site", "site-section", json!({"view": "Ground section", "width": 1200, "height": 400})),
        ("services", "services-3d", json!({"view": "{3D}", "azimuth": 220, "elevation": 40, "width": 1200, "height": 800})),
        ("documents", "documents-plan", json!({"view": "Level 1", "width": 1400, "height": 900})),
        ("documents", "documents-section", json!({"view": "Section A", "width": 1000, "height": 700})),
        ("documents", "documents-camera", json!({"view": "Fixture camera", "width": 1000, "height": 700})),
        ("documents", "documents-sheet", json!({"view": "F-01", "width": 1600, "height": 1130})),
    ];
    let mut wrong = Vec::new();
    for project in ["building", "site", "services", "documents"] {
        let mut s = Session::new();
        let (m, _) = Model::read(&text_of(&dir().join(format!("saved/today-{project}.bimcraft.gz")))).unwrap();
        s.model = std::sync::Arc::new(m);
        for (_, name, p) in views.iter().filter(|v| v.0 == project) {
            let at = std::env::temp_dir().join(format!("bimcraft-baseline-{name}.png"));
            let mut p = p.clone();
            p["path"] = json!(at);
            s.execute("render", &p).unwrap();
            let now = std::fs::read(&at).unwrap();
            let file = dir().join(format!("pictures/{name}.png"));
            if blessing() {
                std::fs::write(&file, &now).unwrap();
            }
            let ((w, h, a), (w2, h2, b)) = (pixels(&std::fs::read(&file).unwrap()), pixels(&now));
            let other = a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p.iter().zip(*q).any(|(x, y)| x.abs_diff(*y) > SHADE)).count();
            let share = other as f64 / f64::from(w * h);
            if (w, h) != (w2, h2) || share > SHARE {
                wrong.push(format!("{name}: {:.2} % of it differs; now {}", share * 100.0, at.display()));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
