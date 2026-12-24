//! The GlobalIds of a project already sent out as IFC: every one stays, whatever else a newer export writes beside them.
#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::io::Read;
    use std::path::Path;

    use bimcraft_core::{ifc, model::Model};
    use serde_json::Value;

    #[test]
    fn our_ifc_guids_are_what_they_were() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/baseline");
        let was: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("figures-extra.json")).unwrap()).unwrap();
        let was = was["ifc_guids"]["ours-33-building"].as_object().unwrap();
        assert!(was.len() > 1000, "{} on record", was.len());
        let mut text = String::new();
        let packed = std::fs::File::open(dir.join("saved/ours-33-building.bimcraft.gz")).unwrap();
        flate2::read::GzDecoder::new(packed).read_to_string(&mut text).unwrap();
        let mut now: BTreeMap<String, String> = BTreeMap::new();
        for line in ifc::export(&Model::from_json(&text).unwrap()).lines() {
            let Some((class, rest)) = line.split_once('=').and_then(|(_, r)| r.trim().split_once('(')) else { continue };
            let Some(id) = rest.strip_prefix('\'').and_then(|r| r.split_once('\'')).map(|(id, _)| id) else { continue };
            if id.len() == 22 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$') {
                assert!(now.insert(id.to_string(), class.to_string()).is_none(), "{id} twice");
            }
        }
        let gone: Vec<String> = was
            .iter()
            .filter(|(id, class)| now.get(*id).map(String::as_str) != class.as_str())
            .map(|(id, class)| format!("{id} {class}: {:?} now", now.get(id)))
            .collect();
        assert!(gone.is_empty(), "{} of {} are not what they were\n{}", gone.len(), was.len(), gone.join("\n"));
    }
}
