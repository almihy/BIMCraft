//! `project_info`: the project's information ([`crate::project_info`]) read, and set.

use serde_json::{Value, json};

use super::{R, bad};
use crate::engine::Session;
use crate::model::{Element, Model};
use crate::project_info::{FIELDS, ProjectInfo};

/// What `info` says, with the project's name and, if it is an element, its id: what `project_info` answers.
fn answer(m: &Model) -> Value {
    let empty = ProjectInfo::default();
    let (id, info) = m.project_info().map_or((None, &empty), |(id, p)| (Some(id), p));
    let mut r = json!({"id": id, "name": m.name, "params": info.params});
    for (key, _) in FIELDS {
        r[key] = json!(info.get(key).unwrap_or(""));
    }
    r
}

/// `project_info`: reads the project's information or sets fields of it, made the first time one is set.
pub(super) fn project_info(s: &mut Session, p: &Value) -> R {
    let c = "project_info";
    let Value::Object(given) = p else { return Err(bad(c, "its params are an object")) };
    let known = |k: &str| k == "name" || k == "params" || FIELDS.iter().any(|(f, _)| *f == k);
    if let Some(k) = given.keys().find(|k| !known(k)) {
        let keys: Vec<&str> = FIELDS.iter().map(|(f, _)| *f).collect();
        return Err(bad(c, format!("`{k}` isn't a field of it; there are name, {}, params", keys.join(", "))));
    }
    let given: Vec<(&String, &Value)> = given.iter().filter(|(_, v)| !v.is_null()).collect();
    if given.is_empty() {
        return Ok(answer(&s.model));
    }
    let mut name = None;
    let mut fields = Vec::new();
    let mut params = None;
    for (k, v) in given {
        match k.as_str() {
            "params" => {
                let Value::Object(o) = v else { return Err(bad(c, "`params` is {parameter: value | null}")) };
                params = Some(o);
            }
            _ => {
                let text = v.as_str().ok_or_else(|| bad(c, format!("`{k}` is text, not {v}")))?;
                if k == "name" {
                    let n = text.trim();
                    if n.is_empty() {
                        return Err(bad(c, "`name`: a project has a name"));
                    }
                    name = Some(n.to_string());
                } else {
                    fields.push((k.as_str(), text.trim().to_string()));
                }
            }
        }
    }
    let m = s.model_mut();
    if let Some(n) = name {
        m.name = n;
    }
    let id = m.project_info_made();
    for (k, v) in fields {
        m.set_info(k, v);
    }
    let Some(Element::ProjectInfo(info)) = m.elements.get_mut(id) else { return Err(bad(c, "the project's information is gone")) };
    for (k, v) in params.into_iter().flatten() {
        if v.is_null() {
            info.params.remove(k);
        } else {
            info.params.insert(k.clone(), v.clone());
        }
    }
    Ok(answer(m))
}
