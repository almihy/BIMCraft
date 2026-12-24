//! A separator beside a straight offset wall's end joins no gap it shouldn't; curved cap gaps stay open.
#[cfg(test)]
mod tests {
    use bimcraft_core::engine::Session;
    use serde_json::{Value, json};

    fn run(s: &mut Session, command: &str, params: Value) -> Value {
        s.execute(command, &params).unwrap_or_else(|error| panic!("{command} {params}: {error}"))
    }

    fn fixture(start: [f64; 2], reversed: bool, rotated: bool, bounding: bool) -> Session {
        let mut s = Session::new();
        let point = |[x, y]: [f64; 2]| if rotated { [-y, x] } else { [x, y] };
        let outer = [[0.0, 0.0], [9600.0, 0.0], [9600.0, 6400.0], [0.0, 6400.0]].map(point);
        run(&mut s, "wall", json!({"points": outer, "closed": true}));
        let mut partition = [[0.0, 3200.0], [4200.0, 3200.0]].map(point);
        let mut separator = [start, [9500.0, 3200.0]].map(point);
        if reversed {
            partition.reverse();
            separator.reverse();
        }
        run(
            &mut s,
            "wall",
            json!({"points": partition, "location": if reversed {"interior-finish"} else {"exterior-finish"},
                "room_bounding": bounding}),
        );
        run(&mut s, "room_separator", json!({"points": separator}));
        for (at, name) in [([2000.0, 1600.0], "South"), ([2000.0, 4800.0], "North")] {
            run(&mut s, "room", json!({"point": point(at), "name": name}));
        }
        s
    }

    fn rooms(s: &mut Session) -> Vec<Value> {
        run(s, "elements", json!({"category": "room"}))["elements"].as_array().unwrap().clone()
    }

    fn assert_areas(s: &mut Session, at: &str, want: [f64; 2]) {
        run(s, "room_area", json!({"at": at}));
        let got = rooms(s);
        assert_eq!(got.len(), 2, "{at}: {got:?}");
        for (room, area) in got.iter().zip(want) {
            assert_eq!(room["enclosed"], true, "{at}: {got:?}");
            assert!(room.get("shares_space_with").is_none(), "{at}: {got:?}");
            assert!((room["area_m2"].as_f64().unwrap() - area).abs() < 1e-6, "{at}: {got:?}");
        }
    }

    #[test]
    fn a_parallel_separator_does_not_join_a_gap_a_wall_side_or_a_nonbounding_wall() {
        for (start, bounding) in [
            ([4250.0, 3200.0], true), // A real gap beyond the end cap.
            ([4100.0, 3200.0], true), // Along the wall's side, not its end.
            ([4200.0, 3250.0], true), // Beside but outside its thickness.
            ([4200.0, 3200.0], false),
        ] {
            let mut s = fixture(start, false, false, bounding);
            let got = rooms(&mut s);
            assert_eq!(got[0]["area_m2"], 61.44, "{start:?} {bounding}: {got:?}");
            assert_eq!(got[1]["enclosed"], false, "{start:?} {bounding}: {got:?}");
            assert_eq!(got[1]["shares_space_with"], got[0]["id"]);
        }
    }

    #[test]
    fn a_curved_wall_end_gap_is_not_closed_by_a_parallel_chord() {
        let mut s = Session::new();
        run(&mut s, "wall", json!({"points": [[0,0],[9600,0],[9600,6400],[0,6400]], "closed": true}));
        run(&mut s, "wall", json!({"points": [[0,3200],[4200,3200]], "arc": 90, "location": "exterior-finish"}));
        // The start is 2.533271 mm beyond the real end cap along its true 45-degree tangent.
        // It is parallel to the final approximation chord, which must not supply a false cap connection.
        let start = [4201.813986211087, 3201.7686006042572];
        let end = [7461.151567268631, 6300.0];
        run(&mut s, "room_separator", json!({"points": [start, end]}));
        run(&mut s, "room", json!({"point": [2000,1600], "name": "South"}));
        let north = run(&mut s, "room", json!({"point": [2000,4800], "name": "North"}));
        assert_eq!(north["area_m2"], 0.0, "the real cap gap must stay open: {north}");
        assert!(north["warning"].as_str().is_some_and(|warning| warning.contains("already in this space")), "{north}");
        let got = rooms(&mut s);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0]["area_m2"], 61.44, "{got:?}");
        assert_eq!(got[1]["enclosed"], false, "{got:?}");
        assert_eq!(got[1]["shares_space_with"], got[0]["id"]);
        let separator = run(&mut s, "elements", json!({"category": "roomseparator"}));
        assert_eq!(separator["elements"][0]["start"], json!(start));
        assert_eq!(separator["elements"][0]["end"], json!(end));
    }

    #[test]
    fn invalid_separator_commands_leave_the_existing_room_journey_intact() {
        let mut s = fixture([4200.0, 3200.0], false, false, true);
        assert_areas(&mut s, "centre", [30.30, 31.14]);
        let before = s.model.clone();
        for params in [
            json!({"points": [[4200,3200]]}),
            json!({"points": [[4200,3200],[4200,3200]]}),
            json!({"points": [[4200,3200],[9500,3200]], "level": "Missing"}),
            json!({"points": [[4200,3200],[1e30,3200]]}),
        ] {
            assert!(s.execute("room_separator", &params).is_err(), "{params}");
            assert_eq!(s.model, before);
        }
        assert_areas(&mut s, "centre", [30.30, 31.14]);
        assert_areas(&mut s, "finish", [28.32, 29.14]);
    }
}
