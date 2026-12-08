//! # vanilla-likeness: behavioural parity suite against vanilla 26.3
//!
//! Expected values come only from the decompiled vanilla 26.3 sources in
//! `/unz` (and the vanilla data generator reports derived from the same
//! build). Each test documents its source path, execution path, rationale
//! and the incorrect behaviours it detects. See
//! `docs/vanilla-likeness/README.md` for running, architecture, status
//! conventions, the coverage inventory and the defect inventory.
//!
//! Run everything:   `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::`
//! Run a subsystem:  `... vanilla_likeness::combat::`
//!
//! Status: every test here is NEWLY AUTHORED and AWAITING INDEPENDENT
//! VALIDATION unless `docs/vanilla-likeness/COVERAGE.md` records approval.
#![allow(dead_code, clippy::too_many_arguments, clippy::type_complexity)]

pub mod generated;
pub mod harness;
pub mod reference;
pub mod vanilla;

mod blocks;
mod combat;
mod crafting;
mod entities;
mod harness_selftest;
mod items;
mod protocol;
mod survival;
mod world;
