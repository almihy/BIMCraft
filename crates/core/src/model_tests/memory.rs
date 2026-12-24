//! `memory`'s tests (`geom`), one of which reads a project the Session made.

use crate::memory::testing::{budget, fake};
use crate::memory::{Budget, PROJECT, Pressure, Swap, SwapWatch, json};
use serde_json::Value;

#[test]
fn a_metered_read_of_json_is_the_one_serde_json_makes() {
    let mut s = crate::engine::Session::new();
    s.script(crate::sample::SAMPLE).unwrap();
    let text = s.model.to_json().unwrap();
    assert_eq!(json(&text, &Budget::none()).unwrap(), serde_json::from_str::<Value>(&text).unwrap());
    let odd = r#"{"a": [1, -2, 18446744073709551615, -9223372036854775808, 1.5e300, 0.1, "xé\n", null, true, {}, []]}"#;
    assert_eq!(json(odd, &Budget::none()).unwrap(), serde_json::from_str::<Value>(odd).unwrap());
    for bad in ["", "{", "[1,]", "{} {}", "nul"] {
        assert_eq!(json(bad, &Budget::none()).unwrap_err(), serde_json::from_str::<Value>(bad).unwrap_err().to_string(), "{bad}");
    }
}

#[test]
fn a_machine_is_said_to_swap_once_when_its_swap_grows_and_memory_runs_short_and_once_more_when_it_stops() {
    let gb = 1u64 << 30;
    let at = |swap: u64, available: u64| Pressure { swap_used: swap, available, total: 16 * gb };
    let mut w = SwapWatch::default();
    // Swap in use already when it starts, plenty free: nothing to say.
    assert_eq!(w.sample(at(2 * gb, 8 * gb)), None);
    // It grows, but memory isn't short: still nothing.
    assert_eq!(w.sample(at(3 * gb, 8 * gb)), None);
    // Short of memory, and a gigabyte more swap than at the start: said once.
    assert_eq!(w.sample(at(3 * gb, gb)), Some(Swap::Began(gb)));
    assert_eq!(w.sample(at(3 * gb + 100, gb / 2)), None);
    assert!(w.swapping());
    // Memory freed: said once more.
    assert_eq!(w.sample(at(3 * gb, 6 * gb)), Some(Swap::Ended));
    assert_eq!(w.sample(at(3 * gb, 6 * gb)), None);
    // Swap freed below where it began is the floor from then on.
    let mut w = SwapWatch::default();
    w.sample(at(4 * gb, 8 * gb));
    w.sample(at(gb, 8 * gb));
    assert_eq!(w.sample(at(gb + gb / 4, gb)), None, "a quarter of a gigabyte is not swapping");
    assert_eq!(w.sample(at(2 * gb, gb)), Some(Swap::Began(gb)));
}

#[test]
fn a_read_too_big_for_whats_free_is_refused_before_it_starts() {
    let meter = fake(Some(4 << 30));
    // 4.3 GB free leaves 3.9 GB: 524 MB of project at 8 times its size is too much, 419 MB isn't.
    let e = Budget::with(&meter, 500 << 20, PROJECT).err().unwrap();
    assert!(e.starts_with("it needs about 4.2 GB of memory and this machine has 4.3 GB free"), "{e}");
    assert!(Budget::with(&meter, 400 << 20, PROJECT).unwrap().is_some());
    // A machine that can't say what's free keeps the caller's fixed limit.
    assert!(Budget::with(&fake(None), u64::MAX, PROJECT).unwrap().is_none());
}

#[test]
fn a_read_that_grows_past_its_budget_is_stopped_with_an_error_not_a_crash() {
    // The fake counts a megabyte each time it is asked, so a budget of a few megabytes runs out within a few values.
    let text = format!("[{}]", vec!["0"; 1000].join(","));
    let e = json(&text, &budget(8_000_000)).unwrap_err();
    assert!(e.starts_with("it took more than the 8 MB of memory this machine had free, so it was stopped"), "{e}");
    assert!(Budget::none().check().is_ok() && Budget::none().left().is_none());
}

#[test]
fn a_read_that_was_stopped_still_says_so_once_what_it_made_is_freed() {
    let budget = budget(8_000_000);
    while budget.check().is_ok() {}
    // Its values are dropped as the error comes back, and the caller asks why: the process is under the budget again.
    fake(Some(0));
    assert!(budget.check().is_err());
}
