use super::*;
use crate::model::Model;

#[test]
fn every_code_reads_names_its_sources_and_keeps_its_own_rules() {
    let all = codes();
    let names: Vec<&str> = all.iter().map(|c| c.code.as_str()).collect();
    assert_eq!(names, ["generic", "nbr-9050", "nbr-9077", "ibc", "din", "jis"]);
    for c in all {
        c.stairs.check().unwrap_or_else(|e| panic!("{}: {e}", c.code));
        assert!(!c.name.is_empty() && !c.note.is_empty(), "{}", c.code);
        assert!(c.code == GENERIC || !c.references.is_empty(), "{} names no source", c.code);
        let r = &c.stairs;
        // What a new stair starts with is inside the code it starts under.
        assert!((r.riser_min..=r.riser_max).contains(&r.riser), "{}", c.code);
        assert!((r.going_min..=r.going_max).contains(&r.going), "{}", c.code);
        assert!((r.step_min..=r.step_max).contains(&(2.0 * r.riser + r.going)), "{}", c.code);
    }
}

#[test]
fn a_file_with_rules_that_cannot_be_is_refused_and_an_unknown_code_is_generic() {
    let mut m = Model::new("x");
    m.building_code = Some("mars".into());
    assert_eq!(m.building_code().code, GENERIC);
    m.check().unwrap();
    let mut rules = code("ibc").unwrap().stairs.clone();
    rules.headroom = f64::NAN;
    m.stair_rules = Some(rules);
    assert!(m.check().unwrap_err().contains("headroom"));
}
