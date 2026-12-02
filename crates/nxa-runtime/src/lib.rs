//! nxa runtime: single-active-run execution loop.
//!
//! M0 scope: one active run with explicit `Busy` rejection, exact-tuple
//! approval binding, live cancellation and absolute deadlines, quarantined
//! worker ownership until termination, a bounded control outbox that never
//! silently drops a required terminal event, contiguous per-run sequencing
//! committed only on successful enqueue, honest cancellation (unknown
//! effects, never rollback claims, never blind retry), and ephemeral-only
//! persistence. Core ports stay synchronous; async adaptation lives at this
//! crate's boundary.

#![forbid(unsafe_code)]

mod delegation;
pub mod policy;
pub mod protocol;
pub mod runtime;
pub mod transport;

pub use delegation::{
    ExplorationClaim, ExplorationDelivery, ExplorationHandoff, ExplorationParent,
    ExplorationPreview, ExplorationProposal, ExplorationResult, ExplorationRole, ExplorationWait,
};
pub use nxa_permissions::{EditEffect, EditOutcome};
pub use policy::Policy;
pub use runtime::{RunState, Runtime, RuntimeConfig, SessionStoreHandle};
pub use transport::{CONTROL_CAPACITY, DATA_CAPACITY, EventStreams, event_is_live};
