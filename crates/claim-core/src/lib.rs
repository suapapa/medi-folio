//! Core engine for `medi-folio`: local vault storage, image pipeline,
//! macOS Keychain credentials, ACP v1 vision bridge, and OpenAI-compatible vision client.

mod acp_command;
pub mod acp_vision;
pub mod config;
pub mod credentials;
pub mod engine;
pub mod error;
pub mod events;
pub mod imaging;
pub mod openai_vision;
pub mod storage;
