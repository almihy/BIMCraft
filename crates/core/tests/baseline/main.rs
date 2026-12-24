//! What the engine did before upstream was merged, kept so that the merge can be judged by it: made-up projects that together
//! hold every kind of element and library entry, the same projects as every published version of ours and upstream saved
//! them, each command's parameters, and pictures. README.md beside this file says how they were made and made again.
//!
//! `BIMCRAFT_BLESS=1` writes what the tests find (what opening changes, the commands, the pictures) in place of comparing it.
//! `BIM_PAR_FIXTURES=<folder>` runs the same check over models that are not in this repository (`private.rs`).
#[cfg(test)]
use bimcraft_core::{engine, family, geom, gltf, graphics, link, model};

#[cfg(test)]
mod commands;
#[cfg(test)]
mod coverage;
#[cfg(test)]
mod extra;
#[cfg(test)]
mod families;
#[cfg(test)]
mod measure;
#[cfg(test)]
mod pictures;
#[cfg(test)]
mod private;
#[cfg(test)]
mod record;
#[cfg(test)]
mod saved;
#[cfg(test)]
mod scene;
