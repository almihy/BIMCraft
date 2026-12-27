//! The same check over models that are not in this repository and are never named: those in the folder `BIM_PAR_FIXTURES`
//! says, saved projects (`.bimcraft`, `.bimcraft.gz`) or models as entries (`.entries.gz`), each with its sidecar there.
use std::path::Path;

use crate::saved::{as_entries, check, check_entries, projects};

/// What is wrong with each of the folder's models that `asked` keeps, by `check` (the model, its sidecar, what to call it).
fn wrong(asked: impl Fn(&Path) -> bool, check: impl Fn(&Path, &Path, &str) -> Vec<String>) -> Vec<String> {
    let Some(folder) = std::env::var_os("BIM_PAR_FIXTURES") else { return Vec::new() };
    let mut wrong = Vec::new();
    for (n, (p, side)) in projects(folder.as_ref()).iter().enumerate().filter(|(_, (p, _))| asked(p)) {
        let name = format!("private model {}", n + 1);
        if !side.exists() {
            wrong.push(format!("{name}: no sidecar"));
            continue;
        }
        wrong.extend(check(p, side, &name));
    }
    wrong
}

#[test]
fn private_models_open_whole_and_save_the_same() {
    let wrong = wrong(|p| !as_entries(p), check);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore = "until 0.6: entries of before are not converted yet"]
fn private_models_kept_as_entries_open_whole_and_are_told_the_same() {
    let mut found = wrong(as_entries, check);
    found.extend(wrong(|_| true, |p, _, name| check_entries(p, name)));
    assert!(found.is_empty(), "{}", found.join("\n"));
}
