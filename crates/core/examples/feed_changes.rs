//! A project's feeds as its editor would send them, for trying a reader of them: whole, then what each command changes, then whole again.
//! `cargo run --release -p bimcraft-core --example feed_changes -- project.bimc out/name 'move {"ids":[7],"by":[0,500]}' ...`
//! writes `out/name.0.feed`, `.1.feed` ..., and `.whole.feed`.

use std::time::Instant;

use bimcraft_core::engine::Session;
use bimcraft_core::feed::{Feeder, feed};
use bimcraft_core::graphics::Look;
use bimcraft_core::view3d::Scene;

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (Some(project), Some(out)) = (args.next(), args.next()) else { return Err("feed_changes project out command...".into()) };
    let mut s = Session::new();
    s.execute("open", &serde_json::json!({ "path": project }))?;
    let mut feeder = Feeder::default();
    let mut send = |s: &Session, n: &str| {
        let t = Instant::now();
        let scene = Scene::new(&s.model);
        let drawn = t.elapsed();
        let f = feeder.next(&s.model, &scene, &Look::of_3d(&s.model))?;
        println!("{n}: {} elements, {} shapes, {} KB; the view {:.1} ms, the feed {:.1}", f.items, f.shapes, f.bytes.len() >> 10, drawn.as_secs_f64() * 1e3, (t.elapsed() - drawn).as_secs_f64() * 1e3);
        std::fs::write(format!("{out}.{n}.feed"), f.bytes).map_err(|e| e.to_string())
    };
    send(&s, "0")?;
    for (n, command) in args.enumerate() {
        let (name, params) = command.split_once(' ').unwrap_or((&command, "{}"));
        let said = s.execute(name, &serde_json::from_str(params).map_err(|e| format!("{command}: {e}"))?)?;
        println!("{command}: {}", said.to_string().chars().take(160).collect::<String>());
        send(&s, &(n + 1).to_string())?;
    }
    std::fs::write(format!("{out}.whole.feed"), feed(&s.model)?.bytes).map_err(|e| e.to_string())
}
