//! Demen — native pure-Rust living-document office suite for `.demen` files.
//!
//! Unites prose, Excel-style spreadsheets, LaTeX/Typst mathematics, data charts,
//! function plots, vector diagrams, and 16:9 presentation slides in a single
//! offline desktop application built with Lipos.
#![forbid(unsafe_code)]

pub mod document_engine;
pub mod recent;
pub mod runtime;
pub mod state;
pub mod templates;
pub mod theme;
pub mod views;
