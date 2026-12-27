//! Opening and linking files of other builds and other shapes: what is refused leaves the open project alone, what is linked
//! stands as it does on its own, and a project in its zip is read as its text is.

use std::collections::{BTreeMap, HashSet};
use std::io::Read;

use serde_json::{Value, json};

use crate::engine::Session;
use crate::ids::Guid;
use crate::model::Model;
use crate::view3d::Scene;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id}: {e}"))
}

/// The text of the saved project `name` of the baseline.
fn saved(name: &str) -> String {
    let path = format!("{}/tests/baseline/saved/{name}.bimcraft.gz", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut text = String::new();
    flate2::read::GzDecoder::new(bytes.as_slice()).read_to_string(&mut text).unwrap();
    text
}

/// The box of each element the 3D view of `m` builds, by GUID, mm.
fn boxes(m: &Model) -> BTreeMap<Guid, [[f64; 3]; 2]> {
    let ids: HashSet<_> = m.elements.keys().copied().collect();
    Scene::new(m).boxes(&ids).into_iter().map(|(id, (lo, hi))| (m.guid(id), [lo, hi])).collect()
}

#[test]
fn a_refused_file_leaves_the_open_project() {
    let mut s = Session::new();
    run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]]}));
    run(&mut s, "wall", json!({"points": [[6000, 0], [6000, 4000]]}));
    let before = s.model.to_json().unwrap();
    let steps: Vec<String> = s.history().into_iter().map(String::from).collect();
    for name in ["building", "documents", "own", "services", "site"] {
        let file = format!("files/{name}.bimcraft");
        s.files.give(&file, saved(&format!("upstream-22-{name}")).into_bytes());
        let error = s.execute("open", &json!({"path": file})).unwrap_err();
        assert!(error.contains("newer"), "{name}: {error}");
        assert_eq!(s.model.to_json().unwrap(), before, "{name}");
        assert_eq!(s.history(), steps, "{name}");
        assert_eq!(s.path, None, "{name}");
    }
    run(&mut s, "undo", json!({}));
    assert_eq!(run(&mut s, "elements", json!({"category": "wall"}))["count"], 1);
}

#[test]
fn a_link_of_an_old_file_draws_as_its_own_project() {
    let text = saved("ours-25-site");
    let mut own = Session::new();
    own.files.give("files/site.bimcraft", text.clone().into_bytes());
    run(&mut own, "open", json!({"path": "files/site.bimcraft"}));
    let alone = boxes(&own.model);
    assert!(alone.len() > 7, "the walls, the floors, the ground and more: {}", alone.len());
    for by_text in [false, true] {
        let mut s = Session::new();
        if by_text {
            run(&mut s, "link", json!({"text": text, "name": "Site"}));
        } else {
            s.files.give("files/site.bimcraft", text.clone().into_bytes());
            run(&mut s, "link", json!({"path": "files/site.bimcraft"}));
        }
        let linked = boxes(&crate::link::seen(&s.model));
        for (guid, own_box) in &alone {
            let category = own.model.elements.get(*guid).map_or("", |e| e.category());
            let there = linked.get(guid).unwrap_or_else(|| panic!("{category} {guid} isn't drawn (by text: {by_text})"));
            let off = own_box.iter().flatten().zip(there.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max);
            assert!(off < 0.01, "{category} {guid} (by text: {by_text}): {own_box:?} alone, {there:?} linked");
        }
    }
}

#[test]
fn a_zipped_project_is_kept_and_opened_as_its_text() {
    let mut s = Session::new();
    s.files.keep_writes = true;
    run(&mut s, "wall", json!({"points": [[0, 0], [6000, 0]]}));
    run(&mut s, "save", json!({"path": "out/plain.bimc"}));
    run(&mut s, "save", json!({"path": "out/zipped.bimc", "compress": true}));
    assert_eq!(s.path, None, "what the front end takes is no file of the project's");
    let written = s.files.take_written();
    let [(_, plain), (_, zipped)] = written.as_slice() else { panic!("{} files", written.len()) };
    assert!(crate::bimc::is_zip(zipped) && !crate::bimc::is_zip(plain));
    let elements = |bytes: &[u8]| {
        let mut t = Session::new();
        t.files.give("files/project.bimc", bytes.to_vec());
        run(&mut t, "open", json!({"path": "files/project.bimc"}));
        let v: Value = serde_json::from_str(&t.model.to_json().unwrap()).unwrap();
        v["elements"].clone()
    };
    let read = elements(plain);
    assert!(read.to_string().contains("\"wall\""), "{read}");
    assert_eq!(elements(zipped), read);
}

/// What reading a project left out and did is in the reply of whatever read it.
#[test]
fn what_reading_a_project_says_is_in_every_reply() {
    let mut v: Value = serde_json::from_str(&saved("ours-33-site")).unwrap();
    // A field no version has, and a parameter named as a field that components have of their own since.
    let ground = v["elements"].as_object().unwrap().iter().find(|(_, e)| e["category"] == "toposolid").unwrap().0.clone();
    v["elements"][&ground]["sparkle"] = json!(3);
    v["parameters"]["Host"] = json!({"kind": "text", "categories": ["component"]});
    let text = v.to_string();
    let says = |r: &Value| {
        assert_eq!(r["left_out"], json!([format!("/elements/{ground}/sparkle")]), "{r}");
        assert!(r["notes"].as_array().is_some_and(|n| n.iter().any(|n| n.as_str().unwrap().contains("`Custom Host`"))), "{r}");
    };
    let mut s = Session::new();
    s.files.give("files/site.bimcraft", text.clone().into_bytes());
    says(&run(&mut s, "link", json!({"path": "files/site.bimcraft"})));
    let r = run(&mut s, "reload", json!({}));
    assert_eq!(r["links"][0]["name"], "site");
    says(&r["links"][0]);
    let host = s.model.to_json().unwrap();
    says(&run(&mut s, "link", json!({"text": text, "name": "Site"})));
    says(&run(&mut s, "graded_region", json!({"source": text})));
    says(&run(&mut s, "insert", json!({"path": "files/site.bimcraft"}))["file"]);
    s.files.give("files/host.bimcraft", host.into_bytes());
    let r = run(&mut s, "open", json!({"path": "files/host.bimcraft"}));
    assert_eq!((r.get("left_out"), r.get("notes")), (None, None), "nothing of its own");
    says(&r["links"][0]);
    says(&run(&mut s, "open", json!({"path": "files/site.bimcraft"})));
}
