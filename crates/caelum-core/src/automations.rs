//! Durable scheduled and event-triggered automations.
//!
//! Definitions, event cursors and bounded run history live in a single-owner
//! SQLite store. A dedicated control actor handles timers and admission, while
//! isolated poll and execution workers keep blocking Git, process and network
//! work off the UI thread.

#![allow(
    dead_code,
    reason = "The scheduler connects these components in a later stack layer"
)]

pub(crate) mod cancellation;
mod executor;
mod model;
mod providers;
mod schedule;
mod source;
mod store;
mod vm;

pub use model::{
    AutomationProvider, AutomationSpec, AutomationView, CronError, ExecutionTarget, Policy,
    RunView, Trigger,
};
pub use vm::artifact::{lookup as run_artifact, lookup_at as run_artifact_at, RunArtifact};

#[cfg(test)]
mod tests;
