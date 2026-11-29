//! Bounded, descriptor-relative reads for Web project browsing and image previews.

use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path};

use nexus_permissions::DirectoryPolicy;

use crate::fs_access::BoundRoot;

const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024;

/// Lists directory entries and reads supported images under one pinned project root.
pub struct ProjectImageReader {
    root: BoundRoot,
    policy: DirectoryPolicy,
}

impl ProjectImageReader {
    /// Binds an already admitted canonical directory without accepting a new target.
    pub fn bind(root: &Path) -> Option<Self> {
        let policy = DirectoryPolicy::new(root).ok()?;
        let bound = BoundRoot::open(root).ok()?;
        if policy.root() != root || bound.path() != root {
            return None;
        }
        Some(Self {
            root: bound,
            policy,
        })
    }

    /// Lists relative names without following links or opening file contents.
    pub fn browse(&self, directory: &str, query: &str) -> Option<Vec<(String, bool)>> {
        use rustix::fs::{Dir, FileType};

        const MAX_VISITED: usize = 4096;
        const MAX_RESULTS: usize = 80;
        let safe = |text: &str| {
            !text.chars().any(|c| {
                c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
        };
        let hidden = |name: &str| {
            name.starts_with('.') || matches!(name, "node_modules" | "target" | "dist" | "vendor")
        };
        if directory.len() > 4096 || query.len() > 256 || !safe(directory) || !safe(query) {
            return None;
        }
        if !directory.is_empty() && directory.split('/').any(|p| p.is_empty() || hidden(p)) {
            return None;
        }
        let relative = Path::new(directory);
        if !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return None;
        }
        let path = self.policy.root().join(relative);
        if self.policy.is_protected(&path) {
            return None;
        }
        let fd = self.root.open_directory(&path).ok()?;
        let entries = Dir::read_from(&fd).ok()?;
        let query = query.to_lowercase();
        let mut results = Vec::new();
        for entry in entries.take(MAX_VISITED).flatten() {
            let Some(name) = entry.file_name().to_str().ok() else {
                continue;
            };
            if hidden(name) || !safe(name) || !name.to_lowercase().contains(&query) {
                continue;
            }
            let is_dir = match entry.file_type() {
                FileType::Directory => true,
                FileType::RegularFile => false,
                _ => continue,
            };
            if !self.policy.is_protected(&path.join(name)) {
                results.push((name.to_owned(), is_dir));
            }
        }
        results.sort_unstable_by(|(a, ad), (b, bd)| bd.cmp(ad).then_with(|| a.cmp(b)));
        results.truncate(MAX_RESULTS);
        Some(results)
    }

    /// Returns bounded bytes for a regular image in this project, or no preview.
    /// SVG bytes are untrusted and must only be decoded in an image context.
    pub fn read(&self, raw: &str) -> Option<Vec<u8>> {
        if raw.is_empty() || raw.len() > 4096 || raw.chars().any(char::is_control) {
            return None;
        }
        let path = Path::new(raw);
        let relative = if path.is_absolute() {
            path.strip_prefix(self.policy.root()).ok()?
        } else {
            path.strip_prefix(".").unwrap_or(path)
        };
        if !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
        {
            return None;
        }
        let extension = relative.extension()?.to_str()?.to_ascii_lowercase();
        if !matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "webp" | "svg") {
            return None;
        }
        let path = self.policy.root().join(relative);
        if self.policy.is_protected(&path) {
            return None;
        }
        let file = self.root.open_file(&path).ok()?;
        let metadata = file.metadata().ok()?;
        if metadata.nlink() != 1 || metadata.len() > MAX_IMAGE_BYTES {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(MAX_IMAGE_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.is_empty() || bytes.len() as u64 > MAX_IMAGE_BYTES {
            return None;
        }
        let matches_image = match extension.as_str() {
            "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
            "jpg" | "jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
            "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
            "svg" => std::str::from_utf8(&bytes).is_ok_and(|text| {
                let text = text.trim_start_matches('\u{feff}').trim_start();
                text.starts_with('<') && text.contains("<svg")
            }),
            _ => false,
        };
        matches_image.then_some(bytes)
    }
}
