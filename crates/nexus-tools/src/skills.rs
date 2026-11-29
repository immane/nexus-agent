//! Bounded local Agent Skills discovery and descriptor-scoped reads.

use crate::fs_access::BoundRoot;
use std::io::{self, BufRead, BufReader, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

const MAX_HEADER_BYTES: usize = 4096;
const MAX_DESCRIPTION_BYTES: usize = 1024;
const MAX_SKILLS: usize = 128;
const MAX_ENTRIES: usize = 512;
/// Maximum bytes returned by an individual Skill read.
pub const MAX_SKILL_BYTES: usize = 16 * 1024;

/// Metadata safe to show without loading an entire Skill.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillMetadata {
    /// Directory name, also declared by the Skill.
    pub name: String,
    /// Short, author-supplied description (not host policy).
    pub description: String,
}

/// Source-qualified Skill identifier. Identical names in different sources
/// never replace each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkillId {
    project: bool,
    name: String,
}

impl SkillId {
    /// Whether the ID belongs to the local user catalog.
    pub fn is_user(&self) -> bool {
        !self.project
    }

    /// Parse `user:name` or `project:name`; paths are never accepted.
    pub fn parse(id: &str) -> io::Result<Self> {
        let (source, name) = id
            .split_once(':')
            .ok_or_else(|| invalid("invalid Skill ID"))?;
        if !valid_name(name) {
            return Err(invalid("invalid Skill ID"));
        }
        let project = match source {
            "user" => false,
            "project" => true,
            _ => return Err(invalid("unknown Skill source")),
        };
        Ok(Self {
            project,
            name: name.to_owned(),
        })
    }
}

impl std::fmt::Display for SkillId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}",
            if self.project { "project" } else { "user" },
            self.name
        )
    }
}

/// Host-selected Skill roots. Construction does not touch the filesystem.
/// The caller must pass a project root only when its Skills are enabled.
pub struct SkillCatalog {
    user_config_dir: Option<PathBuf>,
    trusted_project: Option<PathBuf>,
}

impl SkillCatalog {
    /// Construct a user-only catalog next to the configured Nexus document.
    pub fn for_user_config(path: Option<&Path>) -> Self {
        let default;
        let path = match path {
            Some(path) => Some(path),
            None => {
                default = nexus_config::default_path();
                default.as_deref()
            }
        };
        let parent = path.and_then(Path::parent).map(|dir| {
            if dir.as_os_str().is_empty() {
                Path::new(".")
            } else {
                dir
            }
            .to_owned()
        });
        Self::new(parent, None)
    }

    /// Bind configured roots for discovery on the first catalog operation.
    /// The project path must be the canonical path approved by the host.
    pub fn new(user_config_dir: Option<PathBuf>, trusted_project: Option<PathBuf>) -> Self {
        Self {
            user_config_dir,
            trusted_project,
        }
    }

    /// Discover a bounded, deterministic catalog without opening Skill bodies.
    /// Missing directories are normal; other filesystem failures are explicit.
    pub fn discover(&self) -> io::Result<Vec<(SkillId, SkillMetadata)>> {
        let mut catalog = Vec::new();
        for project in [false, true] {
            let directory = match self.directory(project) {
                Ok(Some(directory)) => directory,
                Ok(None) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            for entry in directory.discover()? {
                let id = SkillId {
                    project,
                    name: entry.name.clone(),
                };
                catalog.push((id, entry));
            }
        }
        Ok(catalog)
    }

    /// Read a Skill from its configured source using a fresh descriptor walk.
    pub fn load(&self, id: &SkillId) -> io::Result<String> {
        self.authorized_directory(id)?.load(&id.name)
    }

    /// Read UTF-8 reference material for a specific enabled Skill.
    pub fn reference(&self, id: &SkillId, relative: &Path) -> io::Result<String> {
        self.authorized_directory(id)?.reference(&id.name, relative)
    }

    fn authorized_directory(&self, id: &SkillId) -> io::Result<SkillDirectory> {
        self.directory(id.project)?.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Skill source is not enabled",
            )
        })
    }

    fn directory(&self, project: bool) -> io::Result<Option<SkillDirectory>> {
        let (parent, subdir) = if project {
            (self.trusted_project.as_deref(), ".agents/skills")
        } else {
            (self.user_config_dir.as_deref(), "skills")
        };
        parent
            .map(|parent| {
                let root = BoundRoot::open(parent)?;
                if project && root.path() != parent {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "approved project path no longer resolves to itself",
                    ));
                }
                SkillDirectory::open_below(&root, Path::new(subdir))
            })
            .transpose()
    }
}

/// One explicitly selected user or project Skill directory.
pub struct SkillDirectory {
    root: BoundRoot,
}

impl SkillDirectory {
    /// Bind a Skill directory below a host-selected parent. Components below
    /// that parent, including the Skill directory itself, must not be symlinks.
    pub fn open(parent: &Path, directory: &Path) -> io::Result<Self> {
        Self::open_below(&BoundRoot::open(parent)?, directory)
    }

    fn open_below(parent: &BoundRoot, directory: &Path) -> io::Result<Self> {
        if directory.as_os_str().is_empty()
            || !directory
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(invalid("invalid Skill directory"));
        }
        let root = parent.bind_directory(&parent.path().join(directory))?;
        Ok(Self { root })
    }

    /// Discover only immediate children, reading bounded metadata. An
    /// invalid Skill does not prevent unrelated Skills from being discovered.
    /// An overlarge directory is rejected instead of using arbitrary disk order.
    pub fn discover(&self) -> io::Result<Vec<SkillMetadata>> {
        let descriptor = self.root.open_directory(self.root.path())?;
        let entries = rustix::fs::Dir::read_from(&descriptor)?;
        let mut names = Vec::new();
        for (index, entry) in entries.enumerate() {
            if index >= MAX_ENTRIES {
                return Err(invalid("too many entries in Skill directory"));
            }
            let entry = entry?;
            if let Ok(name) = entry.file_name().to_str()
                && valid_name(name)
            {
                names.push(name.to_owned());
            }
        }
        names.sort_unstable();
        Ok(names
            .into_iter()
            .filter_map(|name| self.metadata(&name).ok())
            .take(MAX_SKILLS)
            .collect())
    }

    fn metadata(&self, name: &str) -> io::Result<SkillMetadata> {
        let file = self.open_file(name, Path::new("SKILL.md"))?;
        let mut reader = BufReader::with_capacity(1024, file).take((MAX_HEADER_BYTES + 1) as u64);
        let mut header = String::new();
        loop {
            let offset = header.len();
            if reader.read_line(&mut header)? == 0 || header.len() > MAX_HEADER_BYTES {
                return Err(invalid("missing or oversized Skill frontmatter"));
            }
            if offset == 0 && header.trim_end_matches(['\r', '\n']) != "---" {
                return Err(invalid("Skill frontmatter must start on the first line"));
            }
            if offset > 0 && header[offset..].trim_end_matches(['\r', '\n']) == "---" {
                return parse_header(&header, name);
            }
        }
    }

    /// Load the Markdown body, revalidating its metadata against the name.
    pub fn load(&self, name: &str) -> io::Result<String> {
        let content = read_text(self.open_file(name, Path::new("SKILL.md"))?)?;
        let mut lines = content.split_inclusive('\n');
        let opening = lines.next().unwrap_or_default();
        let mut offset = opening.len();
        for line in lines {
            offset += line.len();
            if offset > MAX_HEADER_BYTES {
                break;
            }
            if line.trim_end_matches(['\r', '\n']) == "---" {
                parse_header(&content[..offset], name)?;
                return Ok(content[offset..].to_owned());
            }
        }
        Err(invalid("missing or oversized Skill frontmatter"))
    }

    /// Read UTF-8 reference material below `references/` or `assets/`.
    /// This API cannot open scripts or execute anything.
    pub fn reference(&self, name: &str, relative: &Path) -> io::Result<String> {
        let mut components = relative.components();
        if !matches!(components.next(), Some(Component::Normal(dir)) if dir == "references" || dir == "assets")
            || !matches!(components.next(), Some(Component::Normal(_)))
            || !relative.components().all(|part| {
                matches!(part, Component::Normal(name) if name.to_str().is_some_and(|name| !name.starts_with('.') && !name.contains('\\')))
            })
        {
            return Err(invalid("invalid Skill reference"));
        }
        self.metadata(name)?;
        read_text(self.open_file(name, relative)?)
    }

    fn open_file(&self, name: &str, relative: &Path) -> io::Result<std::fs::File> {
        if !valid_name(name) {
            return Err(invalid("invalid Skill name"));
        }
        let file = self
            .root
            .open_file(&self.root.path().join(name).join(relative))?;
        if file.metadata()?.nlink() != 1 {
            return Err(invalid("linked Skill file"));
        }
        Ok(file)
    }
}

fn read_text(mut file: std::fs::File) -> io::Result<String> {
    let mut text = String::new();
    file.by_ref()
        .take((MAX_SKILL_BYTES + 1) as u64)
        .read_to_string(&mut text)?;
    if text.len() > MAX_SKILL_BYTES
        || text
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(invalid("invalid or oversized Skill text"));
    }
    Ok(text)
}

/// A Skill name is a lower-case ASCII slug with single interior hyphens.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

// Only the two required top-level string fields are interpreted. This is a
// documented frontmatter subset, not a general YAML parser.
fn parse_header(header: &str, directory: &str) -> io::Result<SkillMetadata> {
    let mut lines = header.lines().peekable();
    if lines.next() != Some("---") {
        return Err(invalid("Skill frontmatter must start on the first line"));
    }
    let mut name = None;
    let mut description = None;
    while let Some(line) = lines.next() {
        if line == "---" {
            break;
        }
        let Some((key, raw)) = line.split_once(':') else {
            continue;
        };
        let slot = match key {
            "name" => &mut name,
            "description" => &mut description,
            _ => continue,
        };
        if slot.is_some() {
            return Err(invalid("duplicate Skill metadata"));
        }
        let raw = raw.trim();
        let value = match raw {
            ">" | ">-" | ">+" | "|" | "|-" | "|+" if key == "description" => {
                let mut pieces = Vec::new();
                while lines
                    .peek()
                    .is_some_and(|line| line.starts_with(' ') || line.is_empty())
                {
                    pieces.push(lines.next().expect("peeked line").trim());
                }
                pieces.join(" ")
            }
            raw if raw.starts_with('"') => serde_json::from_str::<String>(raw)
                .map_err(|_| invalid("invalid quoted Skill metadata"))?,
            raw if raw.starts_with('\'') => raw
                .strip_prefix('\'')
                .and_then(|v| v.strip_suffix('\''))
                .ok_or_else(|| invalid("invalid quoted Skill metadata"))?
                .replace("''", "'"),
            raw if raw.starts_with(['&', '*', '!', '[', '{', '#']) => {
                return Err(invalid("unsupported Skill metadata"));
            }
            raw => raw.to_owned(),
        };
        if value.chars().any(char::is_control) {
            return Err(invalid("invalid Skill metadata characters"));
        }
        *slot = Some(value);
    }
    match (name, description) {
        (Some(name), Some(description))
            if name == directory
                && valid_name(&name)
                && !description.trim().is_empty()
                && description.len() <= MAX_DESCRIPTION_BYTES =>
        {
            Ok(SkillMetadata { name, description })
        }
        _ => Err(invalid("invalid Skill name or description")),
    }
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "nexus-skills-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join("skills")).unwrap();
            Self(root)
        }

        fn add(&self, name: &str, document: &str) {
            let dir = self.0.join("skills").join(name);
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("SKILL.md"), document).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn discovery_only_needs_frontmatter_and_is_sorted() {
        let temp = Fixture::new();
        temp.add(
            "review",
            "---\nname: review\ndescription: >-\n  Review\n  changes.\n---\nReview tests.",
        );
        temp.add(
            "large",
            &format!(
                "---\nname: large\ndescription: \"Large body\"\n---\n{}",
                "a".repeat(MAX_SKILL_BYTES)
            ),
        );
        temp.add(
            "invalid",
            "---\nname: wrong\ndescription: Invalid\n---\nBody",
        );
        let dir = SkillDirectory::open(&temp.0, Path::new("skills")).unwrap();
        let discovered = dir.discover().unwrap();
        assert_eq!(
            discovered
                .iter()
                .map(|skill| skill.name.as_str())
                .collect::<Vec<_>>(),
            ["large", "review"]
        );
        assert_eq!(discovered[1].description, "Review changes.");
        assert_eq!(dir.load("review").unwrap(), "Review tests.");
        assert!(dir.load("large").is_err());
        assert!(dir.load("invalid").is_err());
    }

    #[test]
    fn references_reject_escape_symlinks_hardlinks_and_scripts() {
        let temp = Fixture::new();
        temp.add(
            "review",
            "---\nname: review\ndescription: Review changes\n---\nBody",
        );
        let root = temp.0.join("skills/review");
        fs::create_dir(root.join("references")).unwrap();
        fs::create_dir(root.join("scripts")).unwrap();
        fs::write(root.join("scripts/task"), "script").unwrap();
        fs::write(root.join("references/checklist.md"), "Checklist").unwrap();
        fs::write(temp.0.join("secret"), "private").unwrap();
        std::os::unix::fs::symlink(temp.0.join("secret"), root.join("references/link")).unwrap();
        fs::hard_link(temp.0.join("secret"), root.join("references/hardlink")).unwrap();
        std::os::unix::fs::symlink(temp.0.join("skills"), temp.0.join("alias")).unwrap();
        assert!(SkillDirectory::open(&temp.0, Path::new("alias")).is_err());
        let dir = SkillDirectory::open(&temp.0, Path::new("skills")).unwrap();
        assert_eq!(
            dir.reference("review", Path::new("references/checklist.md"))
                .unwrap(),
            "Checklist"
        );
        for path in [
            "references/link",
            "references/hardlink",
            "references/../SKILL.md",
            "scripts/task",
            "/etc/passwd",
        ] {
            assert!(dir.reference("review", Path::new(path)).is_err());
        }
        assert!(dir.load("../review").is_err());
    }

    #[test]
    fn same_name_has_separate_sources_and_project_requires_opt_in() {
        let temp = Fixture::new();
        temp.add(
            "review",
            "---\nname: review\ndescription: User review\n---\nUser",
        );
        let project = temp.0.join("project");
        let skill = project.join(".agents/skills/review");
        fs::create_dir_all(&skill).unwrap();
        fs::write(
            skill.join("SKILL.md"),
            "---\nname: review\ndescription: Project review\n---\nProject",
        )
        .unwrap();
        let user_id = SkillId::parse("user:review").unwrap();
        let project_id = SkillId::parse("project:review").unwrap();
        let user_only = SkillCatalog::new(Some(temp.0.clone()), None);
        assert_eq!(
            user_only.load(&project_id).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        let both = SkillCatalog::new(Some(temp.0.clone()), Some(project.canonicalize().unwrap()));
        let entries = both.discover().unwrap();
        assert_eq!(
            entries
                .into_iter()
                .map(|(id, _)| id.to_string())
                .collect::<Vec<_>>(),
            ["user:review", "project:review"]
        );
        assert_eq!(both.load(&user_id).unwrap(), "User");
        assert_eq!(both.load(&project_id).unwrap(), "Project");
        let alias = temp.0.join("project-alias");
        std::os::unix::fs::symlink(temp.0.join("project"), &alias).unwrap();
        let changed_project = SkillCatalog::new(None, Some(alias));
        assert_eq!(
            changed_project.load(&project_id).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
}
