//! eukhe-tern: a Tern Surface Protocol frontend for Eukhe.
//!
//! The UI model ([`model::App`]) is pure state; [`rpc::Rpc`] owns the
//! `eukhe --mode rpc` child; [`view::build_view`] turns state into a native
//! Tern view tree; [`app`] folds RPC frames and input into new state.

pub mod app;
pub mod autocomplete;
pub mod editor;
pub mod mobile;
pub mod model;
pub mod paste;
pub mod protocol;
pub mod rpc;
pub mod theme;
pub mod view;
