use std::io;
use std::path::{Path, PathBuf};

use crate::ntfs::{BoundRoot, FileIdentity, HeldEntry};

/// The host binds the checkout, profile, and literal known-path lists when
/// constructing the internal ToolPort. No names come from a tool argument.
pub struct InternalProtection {
    checkout: Root,
    profile: Root,
    checkout_names: Vec<&'static str>,
    profile_names: Vec<&'static str>,
}

struct Root {
    configured: PathBuf,
    identity: FileIdentity,
}

impl Root {
    fn bind(path: &Path) -> io::Result<Self> {
        Ok(Self {
            configured: path.to_owned(),
            identity: BoundRoot::open(path)?.identity(),
        })
    }

    fn reopen(&self) -> io::Result<BoundRoot> {
        let root = BoundRoot::open(&self.configured)?;
        if root.identity() != self.identity {
            return Err(changed());
        }
        Ok(root)
    }
}

impl InternalProtection {
    pub fn bind(
        checkout: &Path,
        profile: &Path,
        checkout_names: &[&'static str],
        profile_names: &[&'static str],
    ) -> io::Result<Self> {
        Ok(Self {
            checkout: Root::bind(checkout)?,
            profile: Root::bind(profile)?,
            checkout_names: checkout_names.to_vec(),
            profile_names: profile_names.to_vec(),
        })
    }

    pub(super) fn capture(&self) -> io::Result<Snapshot<'_>> {
        let checkout = self.checkout.reopen()?;
        let profile = self.profile.reopen()?;
        if profile.has_ancestor(checkout.identity())? {
            return Err(changed());
        }
        let checkout_dos = checkout.dos_path()?;
        let profile_dos = profile.dos_path()?;
        let checkout_entries = collect(&checkout, &self.checkout_names)?;
        let profile_entries = collect(&profile, &self.profile_names)?;
        let snapshot = Snapshot {
            checkout,
            profile,
            checkout_dos,
            profile_dos,
            checkout_entries,
            profile_entries,
        };
        snapshot.check_grant(&snapshot.checkout)?;
        Ok(snapshot)
    }
}

type Entry<'a> = (&'a str, Option<HeldEntry>);

pub(super) struct Snapshot<'a> {
    pub(super) checkout: BoundRoot,
    profile: BoundRoot,
    pub(super) checkout_dos: PathBuf,
    profile_dos: PathBuf,
    checkout_entries: Vec<Entry<'a>>,
    profile_entries: Vec<Entry<'a>>,
}

impl Snapshot<'_> {
    pub(super) fn check_grant(&self, directory: &BoundRoot) -> io::Result<()> {
        for (_, held) in self.checkout_entries.iter().chain(&self.profile_entries) {
            if let Some(held) = held
                && directory.has_ancestor(held.identity)?
            {
                return Err(changed());
            }
        }
        Ok(())
    }

    pub(super) fn denied_paths(&self) -> io::Result<Vec<String>> {
        let mut paths = Vec::new();
        for (root, entries) in [
            (&self.checkout_dos, &self.checkout_entries),
            (&self.profile_dos, &self.profile_entries),
        ] {
            for (_, held) in entries {
                if let Some(held) = held {
                    paths.push(
                        root.join(&held.relative)
                            .into_os_string()
                            .into_string()
                            .map_err(|_| changed())?,
                    );
                }
            }
        }
        paths.sort_unstable();
        paths.dedup();
        Ok(paths)
    }

    /// Refuse new entries that appeared during the probe, and require each
    /// held entry's name and identity to keep matching. This cannot promise
    /// coverage for names created after spawn.
    pub(super) fn verify(&self) -> io::Result<()> {
        for (root, entries) in [
            (&self.checkout, &self.checkout_entries),
            (&self.profile, &self.profile_entries),
        ] {
            for (name, held) in entries {
                let expected = held
                    .as_ref()
                    .map(|entry| (entry.identity, entry.relative.as_path()));
                let current = root.hold_entry(Path::new(name))?;
                if current
                    .as_ref()
                    .map(|entry| (entry.identity, entry.relative.as_path()))
                    != expected
                {
                    return Err(changed());
                }
            }
        }
        Ok(())
    }
}

fn collect<'a>(root: &BoundRoot, names: &'a [&str]) -> io::Result<Vec<Entry<'a>>> {
    names
        .iter()
        .map(|name| Ok((*name, root.hold_entry(Path::new(name))?)))
        .collect()
}

fn changed() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Windows protection inventory cannot be bound",
    )
}

#[cfg(test)]
mod tests;
