//! The drawings of a set joined into one DWG, a tab a sheet and the plans side by side in model space
//! (cadcraft-index's `join`): Revit writes a set as a DWG a sheet. Worked in the person's own Arqiflow
//! (web/lib/compute/worker.ts, the job `drawing.join`).

use cadcraft_index::join::{Sheet, join};
use wasm_bindgen::prelude::*;

use crate::err;

/// A set being joined: each sheet given in the set's order, then the DWG of them all. A sheet's bytes are let go once
/// it is read, so a large set is never held twice.
#[wasm_bindgen]
#[derive(Default)]
pub struct Joiner {
    sheets: Vec<Sheet>,
}

#[wasm_bindgen]
impl Joiner {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Joiner {
        Joiner::default()
    }

    /// The next sheet: the name its tab gets ("A-101"), and its DWG.
    pub fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), JsError> {
        let drawing = cadcraft_index::read(bytes, "sheet.dwg").map_err(|e| err(format!("{name}: {e}")))?;
        self.sheets.push(Sheet { name: name.into(), drawing });
        Ok(())
    }

    /// The DWG of the sheets given, of `version` ("2018" ... "2000"; empty: 2018).
    pub fn dwg(self, version: &str) -> Result<Vec<u8>, JsError> {
        let d = join(self.sheets).map_err(err)?;
        crate::convert::written(&d, version).map_err(err)
    }
}
