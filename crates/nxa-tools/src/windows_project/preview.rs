//! Web project browsing and preview reads confined to the startup checkout.

use std::io::Read;
use std::time::{Duration, Instant};

use nxa_core::{ApprovedScope, CancellationToken};

use super::*;

const MAX_IMAGE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_RESULTS: usize = 80;

pub struct ProjectImageReader {
    roots: Roots,
}

impl ProjectImageReader {
    pub fn bind(root: &Path) -> Option<Self> {
        Some(Self {
            roots: bind_roots(root, &profile().ok()?, true).ok()?,
        })
    }

    pub fn browse(&self, directory: &str, query: &str) -> Option<Vec<(String, bool)>> {
        if directory.len() > 4096
            || query.len() > 256
            || directory.contains('\\')
            || !safe(directory)
            || !safe(query)
        {
            return None;
        }
        if !directory.is_empty()
            && directory
                .split('/')
                .any(|name| name.is_empty() || hidden(name))
        {
            return None;
        }
        let path = Path::new(directory);
        let context = context();
        let project = self.roots.project.bind().ok()?;
        let home = self.roots.home.bind().ok()?;
        let initial = Protection::capture(&project, &home, &context).ok()?;
        if initial.blocks_path(path) {
            return None;
        }
        let mut directory = project.open_directory(path).ok()?;
        let actual = directory.actual_path().ok()?;
        if initial.blocks(&actual, directory.identity()) {
            return None;
        }
        let entries = directory.list(MAX_DIRECTORY_SCAN_ENTRIES).ok()?.entries;
        let protection = Protection::capture(&project, &home, &context).ok()?;
        if directory.actual_path().ok()? != actual
            || protection.blocks(&actual, directory.identity())
        {
            return None;
        }
        let query = query.to_lowercase();
        let mut results = Vec::new();
        for entry in entries {
            context.check_active().ok()?;
            let Some(name) = entry
                .name
                .to_str()
                .filter(|name| safe(name) && !hidden(name))
            else {
                continue;
            };
            if !name.to_lowercase().contains(&query) {
                continue;
            }
            let Ok(Some((id, current))) = directory.inspect_entry(&entry.name) else {
                continue;
            };
            if current.parent() == Some(actual.as_path())
                && current.file_name() == Some(entry.name.as_os_str())
                && !protection.blocks(&current, id)
            {
                results.push((name.to_owned(), entry.is_dir));
            }
        }
        results.sort_unstable_by(|(a, ad), (b, bd)| bd.cmp(ad).then_with(|| a.cmp(b)));
        results.truncate(MAX_RESULTS);
        Some(results)
    }

    /// The Server returns these bytes with an opaque content type; the Web
    /// client decodes them as an image, never as a document.
    pub fn read(&self, raw: &str) -> Option<Vec<u8>> {
        if raw.is_empty() || raw.len() > 4096 || !safe(raw) {
            return None;
        }
        let path = Path::new(raw.strip_prefix("./").unwrap_or(raw));
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        if !matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "webp" | "svg") {
            return None;
        }
        let context = context();
        let project = self.roots.project.bind().ok()?;
        let home = self.roots.home.bind().ok()?;
        let protection = Protection::capture(&project, &home, &context).ok()?;
        let bytes = read_verified(&project, &home, path, &protection, &context, |file, _| {
            let mut bytes = Vec::new();
            file.take(MAX_IMAGE_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(file_error)?;
            context.check_active()?;
            Ok(bytes)
        })
        .ok()?;
        if bytes.len() as u64 > MAX_IMAGE_BYTES {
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

fn context() -> ToolContext {
    ToolContext::new(
        1024,
        Duration::ZERO,
        false,
        ApprovedScope::new("preview:project").expect("static scope"),
    )
    .expect("bounded preview context")
    .with_control(
        CancellationToken::new(),
        Instant::now() + Duration::from_secs(5),
    )
}

fn safe(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

fn hidden(name: &str) -> bool {
    name.starts_with('.')
        || ["node_modules", "target", "dist", "vendor"]
            .iter()
            .any(|hidden| name.eq_ignore_ascii_case(hidden))
}
