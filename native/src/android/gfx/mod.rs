//! GPU buffer model + capability probe (lorie architecture, Rust).
//!
//! P1 scope: probe runs at startup and publishes flags; buffer types are
//! descriptors only (consumers arrive in P2+). No behavior change.

pub mod buffer;
pub mod ffi;
pub mod gpu_copy;
pub mod probe;
