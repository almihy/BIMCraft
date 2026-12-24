//! DWG drawings on the command line, read as the apps read them: each new file first in a worker, a child process of the
//! program itself (`bimcraft-cli --dwg-worker`, `cadcraft_dwg::worker`), so a file that brings the decoder down takes only
//! the child with it; then straight into the import, its blocks placed by reference.

use std::path::PathBuf;
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_bimcraft-cli");

fn dir(test: &str) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("bimcraft-cli-dwg-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// What `import_cad` of `path` says, run by the program: its reply, or its error.
fn import(path: &std::path::Path) -> Result<serde_json::Value, String> {
    let cmd = format!("import_cad {}", serde_json::json!({"path": path, "layers": "all"}));
    let out = Command::new(EXE).args(["run", "--cmd", &cmd]).output().map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        return Err(format!("{said}\n{}", String::from_utf8_lossy(&out.stderr)));
    }
    serde_json::from_str(said.lines().last().unwrap_or_default()).map_err(|e| format!("{e}: {said}"))
}

#[test]
fn import_cad_reads_a_dwg_through_the_programs_worker() {
    let path = dir("import").unwrap().join("site.dwg");
    std::fs::write(&path, bimcraft_core::dxf::dwg::sample::plan().unwrap()).unwrap();
    let reply = import(&path).unwrap();
    assert_eq!(
        (reply["source"].as_str(), reply["unit"].as_str(), reply["entities"].as_u64()),
        (Some("site.dwg"), Some("mm"), Some(11)),
        "{reply}"
    );
}

#[test]
fn a_file_that_isnt_a_dwg_says_so_and_the_program_goes_on() {
    let bad = dir("bad").unwrap().join("bad.dwg");
    std::fs::write(&bad, "AC1032 not a drawing at all").unwrap();
    let e = import(&bad).unwrap_err();
    assert!(e.contains("bad.dwg"), "{e}");
}

#[test]
fn export_writes_a_plan_as_dwg_through_a_child_and_it_reads_back() {
    let dir = dir("export").unwrap();
    let to = dir.join("plan.dwg");
    let export = format!("export {}", serde_json::json!({"format": "dwg", "view": "Level 1", "path": to}));
    let formats = Command::new(EXE).args(["run", "--sample", "--cmd", &export, "--cmd", "export_formats"]).output().unwrap();
    let said = String::from_utf8_lossy(&formats.stdout);
    assert!(formats.status.success(), "{said}\n{}", String::from_utf8_lossy(&formats.stderr));
    // Listed as written, but experimental.
    let list: serde_json::Value = serde_json::from_str(said.lines().last().unwrap()).unwrap();
    let dwg = list["formats"].as_array().unwrap().iter().find(|f| f["id"] == "dwg").cloned().unwrap();
    assert_eq!(dwg["status"], "experimental");
    let bytes = std::fs::read(&to).unwrap();
    assert!(bytes.starts_with(b"AC1018"), "{:?}", String::from_utf8_lossy(&bytes[..6.min(bytes.len())]));
    // And it opens again as any DWG does, its layers by category.
    let cmd = format!("import_cad {}", serde_json::json!({"path": to, "layers": "all"}));
    let out = Command::new(EXE).args(["run", "--cmd", &cmd]).output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}\n{}", String::from_utf8_lossy(&out.stderr));
    let reply: serde_json::Value = serde_json::from_str(said.lines().last().unwrap()).unwrap();
    assert_eq!(reply["unit"].as_str(), Some("mm"), "{reply}");
    assert!(reply["entities"].as_u64().unwrap_or(0) > 100, "{reply}");
}

#[test]
fn the_writing_child_says_why_and_stops_when_asked() {
    let dir = dir("write-child").unwrap();
    let e = bimcraft_dwg::write_in_child(Path::new(EXE), b"not a drawing", Duration::from_secs(60), &|| false).unwrap_err();
    assert!(!e.is_empty() && !e.contains("took longer"), "{e}");
    let e = bimcraft_dwg::write_in_child(Path::new(EXE), b"0\nEOF\n", Duration::from_secs(60), &|| true).unwrap_err();
    assert_eq!(e, "cancelled");
    let e = bimcraft_dwg::write_in_child(&dir.join("nowhere.exe"), b"0\nEOF\n", Duration::from_secs(5), &|| false).unwrap_err();
    assert!(e.contains("couldn't start"), "{e}");
}
