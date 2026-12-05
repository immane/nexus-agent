use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::app_data::{AppData, AppDataArea};
use crate::mxc::ProcessRequest;
use crate::ntfs::{BoundRoot, EphemeralFile, FileIdentity, PrivateDirectory};

use super::executor::VerifiedExecutor;
use super::protection::InternalProtection;
use super::staging::hold_regular_file;
use super::{
    Completion, MAX_PROBE_BYTES, Mode, PROBE_TIMEOUT, executor_command, run_controlled,
    validate_probe,
};

const MAX_REQUEST_BYTES: usize = 256 * 1024;
static NEXT_REQUEST: AtomicU64 = AtomicU64::new(0);

/// Private request storage bound to one checkout. Callers cannot select a
/// request file or a staging area under the checkout.
pub struct InternalStaging {
    area: PrivateDirectory,
    path: PathBuf,
    checkout: FileIdentity,
}

impl InternalStaging {
    /// Open the fixed MXC area in the current user's Local AppData.
    pub fn open(project: &Path) -> io::Result<Self> {
        Self::bind(project, || AppData::open_for_project(project))
    }

    /// Use the same placement and ownership rules with synthetic app data.
    /// Only for the opt-in native fixture; not a runtime configuration path.
    #[doc(hidden)]
    pub fn open_fixture(project: &Path, fixture_local_app_data: &Path) -> io::Result<Self> {
        Self::bind(project, || {
            AppData::open_at(fixture_local_app_data, project)
        })
    }

    fn bind(project: &Path, app_data: impl FnOnce() -> io::Result<AppData>) -> io::Result<Self> {
        let checkout = BoundRoot::open(project)?;
        let area = app_data()?.open_area(AppDataArea::MxcRequests)?;
        let path = area.dos_path()?;
        super::super::request::validate_policy_path(path_text(&path)?)?;
        Ok(Self {
            area,
            path,
            checkout: checkout.identity(),
        })
    }

    fn create(&self) -> io::Result<(PathBuf, EphemeralFile<'_>)> {
        for _ in 0..32 {
            let serial = NEXT_REQUEST.fetch_add(1, Ordering::Relaxed);
            let path = self
                .path
                .join(format!("N{:08X}{serial:016X}.json", std::process::id()));
            match self
                .area
                .create_ephemeral(path.file_name().expect("fixed request leaf"))
            {
                Ok(file) => return Ok((path, file)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "private MXC request names exhausted",
        ))
    }

    #[cfg(feature = "mxc-beta")]
    pub(crate) fn private_root(&self) -> io::Result<BoundRoot> {
        BoundRoot::open(
            self.path.parent().ok_or_else(|| {
                super::super::invalid("MXC request staging has no private parent")
            })?,
        )
    }
}

fn path_text(path: &Path) -> io::Result<&str> {
    path.to_str()
        .ok_or_else(|| super::super::invalid("unsupported private MXC path"))
}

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
    CleanupUnconfirmed { launch_attempted: bool },
    Unconfirmed,
}

/// One call from the internal ToolPort fixture. The host selects a trusted
/// installation and checkout-bound private store. The launcher verifies
/// and holds the pinned executor before staging any request.
pub fn run_internal(
    executor: &Path,
    staging: &InternalStaging,
    protection: &InternalProtection,
    request: &ProcessRequest<'_>,
    capture_limit: usize,
    deadline: Instant,
    cancelled: impl Fn() -> bool,
) -> Result<InternalOutput, InternalFailure> {
    run_with_private_root(
        executor,
        staging,
        protection,
        request,
        None,
        capture_limit,
        deadline,
        cancelled,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run_with_private_root(
    executor: &Path,
    staging: &InternalStaging,
    protection: &InternalProtection,
    request: &ProcessRequest<'_>,
    private_root: Option<&BoundRoot>,
    capture_limit: usize,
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
    if !request.denied_paths.is_empty() {
        return Err(Refused);
    }
    let checkout = BoundRoot::open(Path::new(request.checkout)).map_err(|_| Refused)?;
    let snapshot = protection.capture().map_err(|_| Refused)?;
    if checkout.identity() != staging.checkout
        || checkout.identity() != snapshot.checkout.identity()
    {
        return Err(Refused);
    }
    let check_private_grant = |granted: &BoundRoot| -> Result<(), InternalFailure> {
        if let Some(private_root) = private_root
            && (granted
                .has_ancestor(private_root.identity())
                .map_err(|_| Refused)?
                || private_root
                    .has_ancestor(granted.identity())
                    .map_err(|_| Refused)?)
        {
            return Err(Refused);
        }
        Ok(())
    };
    check_private_grant(&checkout)?;
    let executor = VerifiedExecutor::open(executor).map_err(|_| Refused)?;
    let workload = Path::new(request.executable);
    let workload_root = BoundRoot::open(workload.parent().ok_or(Refused)?).map_err(|_| Refused)?;
    check_private_grant(&workload_root)?;
    for root in [&executor.directory, &workload_root] {
        snapshot.check_grant(root).map_err(|_| Refused)?;
        if root
            .has_ancestor(checkout.identity())
            .map_err(|_| Refused)?
        {
            return Err(Refused);
        }
    }
    let stage_id = staging.area.identity().map_err(|_| Refused)?;
    // A more specific grant must not reopen a child of the staging deny.
    let mut read_only = Vec::with_capacity(request.read_only_paths.len());
    for path in request.read_only_paths {
        let granted = BoundRoot::open(Path::new(path)).map_err(|_| Refused)?;
        check_private_grant(&granted)?;
        snapshot.check_grant(&granted).map_err(|_| Refused)?;
        if granted.has_ancestor(stage_id).map_err(|_| Refused)? {
            return Err(Refused);
        }
        read_only.push(granted);
    }
    let _workload = hold_regular_file(workload).map_err(|_| Refused)?;
    let denied_paths = snapshot.denied_paths().map_err(|_| Refused)?;
    let mut denied: Vec<_> = denied_paths.iter().map(String::as_str).collect();
    let private_path = private_root
        .map(BoundRoot::dos_path)
        .transpose()
        .map_err(|_| Refused)?;
    denied.push(path_text(private_path.as_deref().unwrap_or(&staging.path)).map_err(|_| Refused)?);
    let encoded = ProcessRequest {
        checkout: path_text(&snapshot.checkout_dos).map_err(|_| Refused)?,
        denied_paths: &denied,
        ..*request
    }
    .to_json()
    .map_err(|_| Refused)?;
    if encoded.len() > MAX_REQUEST_BYTES {
        return Err(Refused);
    }
    remaining()?;
    let (config, mut locked) = staging.create().map_err(|_| Refused)?;
    let mut launch_attempted = false;
    let result = (|| {
        locked
            .write_request(encoded.as_bytes())
            .map_err(|_| Refused)?;
        let mut probe =
            executor_command(&executor.path, &config, Mode::Probe).map_err(|_| Refused)?;
        let mut launch =
            executor_command(&executor.path, &config, Mode::FixtureLaunch).map_err(|_| Refused)?;
        if private_root.is_some() {
            // The Beta host uses the bound Windows and Known Folder paths,
            // not the parent environment's versions of these launch values.
            for command in [&mut probe, &mut launch] {
                command
                    .env("SystemRoot", request.system_root)
                    .env("SystemDrive", &request.system_root[..2])
                    .env("LOCALAPPDATA", request.local_app_data);
            }
        }
        let result = run_controlled(
            &mut probe,
            remaining()?.min(PROBE_TIMEOUT),
            MAX_PROBE_BYTES,
            |_, _| Ok(cancelled()),
        );
        remaining()?;
        let result = result.map_err(|_| Refused)?;
        if result.completion != Completion::Exited {
            return Err(Refused);
        }
        validate_probe(result.status.success(), &result.stdout, request.network)
            .map_err(|_| Refused)?;
        snapshot.verify().map_err(|_| Refused)?;
        let budget = remaining()?;
        launch_attempted = true;
        let output = run_controlled(&mut launch, budget, capture_limit, |_, _| Ok(cancelled()))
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
    })();
    if locked.finish().is_err() {
        return Err(InternalFailure::CleanupUnconfirmed { launch_attempted });
    }
    result
}

#[cfg(test)]
mod tests;
