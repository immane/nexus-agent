use std::path::Path;
use std::time::Instant;

use crate::mxc::{NetworkPolicy, ProcessRequest};
use crate::ntfs::BoundRoot;

use super::staging::{hold_regular_file, stage_request};
use super::{Completion, Mode, PROBE_TIMEOUT, executor_command, run_controlled, validate_probe};

#[derive(Debug, PartialEq, Eq)]
pub enum InternalCompletion {
    Exited { success: bool },
    Cancelled,
    Deadline,
}

pub struct InternalOutput {
    pub completion: InternalCompletion,
    pub stdout: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InternalFailure {
    Refused,
    CancelledBeforeLaunch,
    DeadlineBeforeLaunch,
    Unconfirmed,
}

/// One offline call from the internal ToolPort fixture. The host supplies a
/// hash-verified executor installation and an empty, disposable staging
/// directory outside the checkout. The host owns deletion of that directory
/// even on failure. This is not a general command-registration API.
pub fn run_internal(
    executor: &Path,
    staging: &Path,
    request: &ProcessRequest<'_>,
    deadline: Instant,
    cancelled: impl Fn() -> bool,
) -> Result<InternalOutput, InternalFailure> {
    use InternalFailure::{CancelledBeforeLaunch, DeadlineBeforeLaunch, Refused, Unconfirmed};

    let remaining = || {
        if cancelled() {
            return Err(CancelledBeforeLaunch);
        }
        let duration = deadline.saturating_duration_since(Instant::now());
        if duration.is_zero() {
            return Err(DeadlineBeforeLaunch);
        }
        Ok(duration)
    };
    remaining()?;
    if !matches!(request.network, NetworkPolicy::Offline) {
        return Err(Refused);
    }
    let encoded = request.to_json().map_err(|_| Refused)?;
    let checkout = BoundRoot::open(Path::new(request.checkout)).map_err(|_| Refused)?;
    let staging_binding = BoundRoot::open(staging).map_err(|_| Refused)?;
    let executor_root = BoundRoot::open(executor.parent().ok_or(Refused)?).map_err(|_| Refused)?;
    let workload = Path::new(request.executable);
    let workload_root = BoundRoot::open(workload.parent().ok_or(Refused)?).map_err(|_| Refused)?;
    for root in [&staging_binding, &executor_root, &workload_root] {
        if root
            .has_ancestor(checkout.identity())
            .map_err(|_| Refused)?
        {
            return Err(Refused);
        }
    }
    let _executor = hold_regular_file(executor).map_err(|_| Refused)?;
    let _workload = hold_regular_file(workload).map_err(|_| Refused)?;
    let config = staging.join("request.json");
    let mut probe = executor_command(executor, &config, Mode::Probe).map_err(|_| Refused)?;
    let mut launch =
        executor_command(executor, &config, Mode::FixtureLaunch).map_err(|_| Refused)?;
    let _locked = stage_request(&config, encoded.as_bytes()).map_err(|_| Refused)?;
    let result = run_controlled(&mut probe, remaining()?.min(PROBE_TIMEOUT), |_, _| {
        Ok(cancelled())
    });
    // Probe-only failures cannot apply workload effects. Observe cancellation
    // and the real call deadline before interpreting the probe result.
    remaining()?;
    let result = result.map_err(|_| Refused)?;
    if result.completion != Completion::Exited {
        return Err(Refused);
    }
    validate_probe(result.status.success(), &result.stdout, request.network)
        .map_err(|_| Refused)?;
    // Recheck after parsing and pass only the remaining call budget to launch.
    let output = run_controlled(&mut launch, remaining()?, |_, _| Ok(cancelled()))
        .map_err(|_| Unconfirmed)?;
    Ok(InternalOutput {
        completion: match output.completion {
            Completion::Exited => InternalCompletion::Exited {
                success: output.status.success(),
            },
            Completion::Cancelled => InternalCompletion::Cancelled,
            Completion::HostDeadline => InternalCompletion::Deadline,
        },
        stdout: output.stdout,
    })
}
