//! `Model::read`: what a project says it is, which road its text takes, and an old one converted once.

use std::cell::Cell;
use std::io::Read as _;
use std::path::PathBuf;

use flate2::read::GzDecoder;
use serde_json::{Value, json};

use crate::convert::{LINEAGE, MERGED_FORMAT, MERGED_FROM};
use crate::memory::Budget;
use crate::model::{FORMAT, Model};

thread_local! {
    /// How many files this thread has read on every core to the end.
    pub(super) static FAST: Cell<u32> = const { Cell::new(0) };
}

/// The projects saved by every engine, by name, whose names begin with `of`.
fn saved(of: &str) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(folder())
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with(of) && n.ends_with(".bimcraft.gz"))
        .collect();
    files.sort();
    files
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../core/tests/baseline/saved")
}

fn text(file: &str) -> String {
    let mut out = String::new();
    GzDecoder::new(std::fs::File::open(folder().join(file)).unwrap()).read_to_string(&mut out).unwrap();
    out
}

fn on_every_core(text: &str) -> Option<(Model, Vec<String>)> {
    Model::read_on_every_core(text, &Budget::none()).unwrap()
}

fn says(m: &Model) -> (u32, &str, u32) {
    (m.format, m.lineage.as_str(), m.upstream)
}

#[test]
fn a_new_project_says_it_is_merged() {
    let m = Model::new("New");
    assert_eq!(says(&m), (MERGED_FORMAT, LINEAGE, FORMAT));
    let file: Value = serde_json::from_str(&m.to_json().unwrap()).unwrap();
    assert_eq!((&file["format"], &file["lineage"], &file["upstream"]), (&json!(MERGED_FORMAT), &json!(LINEAGE), &json!(FORMAT)));
    // And so does one read, whatever it was.
    for file in ["ours-18-building.bimcraft.gz", "ours-33-building.bimcraft.gz", "upstream-17-building.bimcraft.gz"] {
        assert_eq!(says(&Model::read(&text(file)).unwrap().0), (MERGED_FORMAT, LINEAGE, FORMAT), "{file}");
    }
}

#[test]
fn an_old_file_never_takes_the_fast_road() {
    let files: Vec<String> = ["ours-", "upstream-", "today-"].into_iter().flat_map(saved).collect();
    assert!(files.len() > 70, "{}", files.len());
    for file in files {
        assert!(on_every_core(&text(&file)).is_none(), "{file}");
    }
    // Nor one that says only half of it, or another's lineage: the whole read converts it, or says why not.
    let new: Value = serde_json::from_str(&Model::new("New").to_json().unwrap()).unwrap();
    let with = |key: &str, to: Value| {
        let mut v = new.clone();
        v[key] = to;
        v.to_string()
    };
    let mut bare = new.clone();
    bare.as_object_mut().unwrap().remove("lineage");
    let others = [
        bare.to_string(),
        with("lineage", json!("")),
        with("lineage", json!("other")),
        with("format", json!(FORMAT)),
        with("format", json!(MERGED_FROM - 1)),
        with("format", json!(MERGED_FORMAT + 1)),
    ];
    for text in others {
        assert!(on_every_core(&text).is_none(), "{text:.80}");
    }
}

#[test]
fn a_merged_file_takes_the_fast_road() {
    let text = Model::read(&text("ours-33-building.bimcraft.gz")).unwrap().0.to_json().unwrap();
    let before = FAST.get();
    let read = Model::read(&text).unwrap();
    assert_eq!(FAST.get(), before + 1);
    assert!(read.1.is_empty(), "{:?}", read.1);
    // Which is what the whole read makes of it.
    assert_eq!(read, Model::read_whole(&text, &Budget::none()).unwrap());
}

#[test]
fn converting_twice_changes_nothing() {
    let files = saved("ours-");
    // A conversion is known by its thread, so each kind of project has one of its own.
    let kinds = ["building", "documents", "services", "site"];
    assert!(files.iter().all(|f| kinds.iter().any(|k| f.contains(k))), "{files:?}");
    std::thread::scope(|s| {
        for kind in kinds {
            let of: Vec<&String> = files.iter().filter(|f| f.contains(kind)).collect();
            assert!(!of.is_empty(), "{kind}");
            s.spawn(move || of.into_iter().for_each(|file| converts_once(file)));
        }
    });
}

/// Project `file`, read and written, is the same text read and written again.
fn converts_once(file: &str) {
    // Held while it is read again: a drawing's file is packed once for all who hold it, whichever project packed it.
    let (first, _) = Model::read(&text(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let once = first.to_json().unwrap();
    let (again, left_out) = Model::read(&once).unwrap_or_else(|e| panic!("{file}, converted: {e}"));
    assert!(left_out.is_empty(), "{file}: {left_out:?}");
    let twice = again.to_json().unwrap();
    // Where they part, not two whole projects.
    let at = once.bytes().zip(twice.bytes()).position(|(a, b)| a != b).unwrap_or(once.len().min(twice.len()));
    let near = |t: &str| String::from_utf8_lossy(&t.as_bytes()[at.saturating_sub(80)..(at + 80).min(t.len())]).into_owned();
    assert!(once == twice, "{file}, at {at}:\n{}\n{}", near(&once), near(&twice));
}

#[test]
fn a_project_whose_title_block_says_more_than_the_information_holds_opens() {
    let mut v: Value = serde_json::from_str(&text("ours-33-documents.bimcraft.gz")).unwrap();
    let client = "x".repeat(300);
    v["title_values"]["CLIENT"] = json!(client);
    let author = json!({"key": "AUTHOR", "scope": "sheet", "default": "A. Person\nB. Person"});
    v["title_blocks"]["Fixture title"]["fields"].as_array_mut().unwrap().push(author);
    let (m, left_out) = Model::read(&v.to_string()).unwrap();
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(m.check(), Ok(()));
    // The sheet drawn with it letters the whole client, and the author in one line.
    let said = crate::titleblock::values(&m, 100_074, "");
    assert_eq!((said["CLIENT"].as_str(), said["AUTHOR"].as_str()), (client.as_str(), "A. Person B. Person"));
}
