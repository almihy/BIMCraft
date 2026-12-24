//! `bimc`'s test that writes a model the Session made.

use crate::bimc::json;

#[test]
fn a_model_written_on_every_core_is_the_json_serde_writes_of_it() {
    let mut s = crate::engine::Session::new();
    s.script(crate::sample::SAMPLE).unwrap();
    let m = &s.model;
    let mut bare = (**m).clone();
    bare.elements = crate::ids::Elements::new();
    assert_eq!(json(&bare, &m.elements).unwrap(), serde_json::to_string(&**m).unwrap());
}
