//! Bounded, descriptor-relative reads for Web project browsing and image previews.

use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path};

use nxa_permissions::DirectoryPolicy;

use crate::contract::{
    BROWSE_RESULT_LIMIT, BROWSE_SCAN_LIMIT, IMAGE_MAX_BYTES, MAX_PATH_LEN, MAX_QUERY_LEN,
    image_extension, image_matches,
};
use crate::fs_access::BoundRoot;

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

        let safe = |text: &str| {
            !text.chars().any(|c| {
                c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
        };
        let hidden = |name: &str| {
            name.starts_with('.') || matches!(name, "node_modules" | "target" | "dist" | "vendor")
        };
        if directory.len() > MAX_PATH_LEN
            || query.len() > MAX_QUERY_LEN
            || !safe(directory)
            || !safe(query)
        {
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
        for entry in entries.take(BROWSE_SCAN_LIMIT).flatten() {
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
        results.truncate(BROWSE_RESULT_LIMIT);
        Some(results)
    }

    /// Returns bounded bytes for a regular image in this project, or no preview.
    /// SVG bytes are untrusted and must only be decoded in an image context.
    pub fn read(&self, raw: &str) -> Option<Vec<u8>> {
        if raw.is_empty() || raw.len() > MAX_PATH_LEN || raw.chars().any(char::is_control) {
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
        let extension = image_extension(relative)?;
        let path = self.policy.root().join(relative);
        if self.policy.is_protected(&path) {
            return None;
        }
        let file = self.root.open_file(&path).ok()?;
        let metadata = file.metadata().ok()?;
        if metadata.nlink() != 1 || metadata.len() > IMAGE_MAX_BYTES {
            return None;
        }
        let mut bytes = Vec::new();
        file.take(IMAGE_MAX_BYTES + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.is_empty() || bytes.len() as u64 > IMAGE_MAX_BYTES {
            return None;
        }
        image_matches(&extension, &bytes).then_some(bytes)
    }
}
