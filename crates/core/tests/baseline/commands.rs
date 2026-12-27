//! Every command by its id, with its label, shortcuts and parameters (`commands.json`).
use std::collections::BTreeMap;

use bimcraft_core::engine::commands;
use serde_json::{Value, json};

use crate::scene::{blessing, dir};

#[test]
fn the_commands_and_their_parameters_are_those_recorded() {
    let now: BTreeMap<&str, Value> = commands()
        .iter()
        .map(|c| (c.id, json!({"label": c.label, "aliases": c.aliases, "params": c.params, "undoable": c.undoable})))
        .collect();
    let file = dir().join("commands.json");
    if blessing() {
        std::fs::write(&file, serde_json::to_string_pretty(&now).unwrap() + "\n").unwrap();
    }
    let was: BTreeMap<String, Value> = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let mut differ: Vec<String> =
        was.iter().filter(|(id, _)| !now.contains_key(id.as_str())).map(|(id, _)| format!("gone: {id}")).collect();
    for (id, c) in &now {
        match was.get(*id) {
            None => differ.push(format!("new: {id}")),
            Some(w) => differ.extend((w.as_object().unwrap().iter()).filter(|(k, v)| c[*k] != **v).map(|(k, _)| format!("{id}: its {k}"))),
        }
    }
    assert!(differ.is_empty(), "{} differ:\n{}", differ.len(), differ.join("\n"));
}
