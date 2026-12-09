//! Pure domain logic for `medi-folio`.
//!
//! Zero GPUI, zero async runtime, zero network, zero filesystem side-effects.

pub mod error;
pub mod json_extract;
pub mod kcd;
pub mod models;
pub mod normalize;
pub mod prompts;
pub mod yaml_summary;
