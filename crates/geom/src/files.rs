//! The files a session's commands read and write. On a desktop they are on disk, by their paths. A front end with no disk
//! of its own (a browser page, a server that keeps its files in a store) gives the engine a file's bytes under a name
//! ([`Files::give`]) and then names it as a command's `path`, as it would a file on disk: `open`, `link`, `insert`,
//! `import_cad`, `point_cloud`, a `material`'s picture and `family` read it from there. What a command writes (`save` as
//! IFC, glTF, PDF, PNG or SVG, `render` to a file, a schedule's CSV) stays here for it to take ([`Files::take_written`])
//! when the session keeps its writes ([`Files::keep_writes`]), which in a browser it always does.

use std::collections::BTreeMap;
use std::io::{Error, ErrorKind};
use std::path::Path;
use std::sync::Arc;

mod extensions;
pub use extensions::*;

/// The files given to a session by name, each read as a file at that path would be. Cheap to clone: the bytes are shared.
#[derive(Clone, Debug, Default)]
pub struct Given(BTreeMap<String, Arc<Vec<u8>>>);

/// A path as files are given under it: with `/` between its parts, so `a\b.ifc` and `a/b.ifc` are the same file.
fn key(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

impl Given {
    /// The bytes given at `path`, if they were.
    pub fn get(&self, path: &Path) -> Option<&Arc<Vec<u8>>> {
        if self.0.is_empty() {
            return None;
        }
        self.0.get(&key(path))
    }

    /// Whether a file was given at `path`.
    pub fn has(&self, path: &Path) -> bool {
        self.get(path).is_some()
    }

    /// The names given, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }

    /// The size of the file at `path`: the one given there, else the one on disk.
    pub fn size(&self, path: &Path) -> std::io::Result<u64> {
        match self.get(path) {
            Some(bytes) => Ok(bytes.len() as u64),
            None => disk(path).and_then(|_| std::fs::metadata(path)).map(|m| m.len()),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The bytes of the file at `path`: the one given there, else the one on disk.
    pub fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        match self.get(path) {
            Some(bytes) => Ok(bytes.as_ref().clone()),
            None => disk(path).and_then(|_| std::fs::read(path)),
        }
    }

    /// The text of the file at `path`, as [`Given::read`] reads it.
    pub fn read_to_string(&self, path: &Path) -> std::io::Result<String> {
        String::from_utf8(self.read(path)?).map_err(|_| Error::new(ErrorKind::InvalidData, "stream did not contain valid UTF-8"))
    }
}

/// Whether the disk may be read: never in a browser, which has none, and the page names what it gave.
fn disk(path: &Path) -> std::io::Result<()> {
    if cfg!(target_arch = "wasm32") {
        return Err(Error::new(ErrorKind::NotFound, format!("no file was given as `{}`", key(path))));
    }
    Ok(())
}

/// What a session's commands read and write besides the disk.
#[derive(Clone, Debug, Default)]
pub struct Files {
    pub given: Given,
    /// What commands wrote, by the path each was written to, oldest first, while the session keeps its writes.
    written: Vec<(String, Vec<u8>)>,
    /// Whether what commands write stays here rather than going to disk. In a browser it always does.
    pub keep_writes: bool,
}

impl Files {
    /// Gives the file `name` (a path, as a command names it: "files/12/Plan.dxf"), its `bytes`; given again, the newer bytes.
    pub fn give(&mut self, name: &str, bytes: Vec<u8>) {
        self.given.0.insert(key(Path::new(name)), Arc::new(bytes));
    }

    /// Lets go of the file given as `name`, or of all of them with none.
    pub fn forget(&mut self, name: Option<&str>) {
        match name {
            Some(n) => {
                self.given.0.remove(&key(Path::new(n)));
            }
            None => self.given.0.clear(),
        }
    }

    /// Whether what commands write stays here.
    pub fn keeps_writes(&self) -> bool {
        self.keep_writes || cfg!(target_arch = "wasm32")
    }

    /// Writes `bytes` to `path`: kept here when the session keeps its writes (a file written twice is kept as the second),
    /// else on disk.
    pub fn write(&mut self, path: &Path, bytes: Vec<u8>) -> std::io::Result<()> {
        if self.keeps_writes() {
            let name = key(path);
            self.written.retain(|(n, _)| *n != name);
            self.written.push((name, bytes));
            return Ok(());
        }
        std::fs::write(path, bytes)
    }

    /// The files written since the last call, by the paths they were written to, oldest first.
    pub fn take_written(&mut self) -> Vec<(String, Vec<u8>)> {
        std::mem::take(&mut self.written)
    }

    /// Whether anything was written that is not taken yet.
    pub fn has_written(&self) -> bool {
        !self.written.is_empty()
    }
}

/// Standard base64, for images in JSON replies.
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]) } else { '=' });
        }
    }
    out
}

/// UTC date and time of a Unix time, ISO 8601.
pub fn utc(secs: u64) -> String {
    // Days to civil date: Howard Hinnant's algorithm.
    let z = (secs / 86_400) as i64 + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    let t = secs % 86_400;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", t / 3600, t % 3600 / 60, t % 60)
}
