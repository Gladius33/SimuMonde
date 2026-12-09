#![forbid(unsafe_code)]

//! Minimal renderer-independent simulation primitives.
pub mod causal_trace;
pub mod command_checkpoint;
pub mod command_receipts;
pub mod command_transaction;
pub mod extension_checkpoint;
pub mod lod;
pub mod observation_delta;
pub mod observation_history;
pub mod observation_sample;
pub mod render_frame;
pub mod reviewed_workload_frame;
pub mod rng;
pub mod scheduler;
pub mod scheduler_checkpoint;
pub mod telemetry;
