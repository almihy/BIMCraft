//! The same check over models that are not in this repository and are never named: those in the folder `BIM_PAR_FIXTURES`
//! says, saved projects (`.bimcraft`, `.bimcraft.gz`) or models as entries (`.entries.gz`), each with its sidecar there.
use crate::saved::{check, projects};

#[test]
fn private_models_open_whole_and_save_the_same() {
    let Some(folder) = std::env::var_os("BIM_PAR_FIXTURES") else { return };
    let mut wrong = Vec::new();
    for (n, (p, side)) in projects(folder.as_ref()).iter().enumerate() {
        let name = format!("private model {}", n + 1);
        if !side.exists() {
            wrong.push(format!("{name}: no sidecar"));
            continue;
        }
        wrong.extend(check(p, side, &name));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
