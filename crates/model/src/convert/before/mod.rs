//! Our families' shape and builder of formats 18 to 33, kept to read them by. Never changed.
//!
//! `family.rs` holds what a family was and how its solids were built, `parametric.rs` its references, dimensions and nested parts,
//! `shapes.rs` its blends, sweeps and arcs, `cutting.rs` what its voids cut. What a family is today is `crate::family`'s: the two
//! share no type, so neither can change the other.

// The conversion reads some of it and the reader of Revit's families the rest.
#![allow(dead_code, unused_imports)]

pub(crate) mod cutting;
pub(crate) mod family;
pub(crate) mod parametric;
pub(crate) mod shapes;
