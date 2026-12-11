use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;
use uuid::Uuid;

pub const DEFAULT_EXTENSION: &str = "md";
pub const OPENABLE_EXTENSIONS: &[&str] = &["md", "markdown", "txt"];

/// Unsaved work copied aside against a crash.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Draft {
    pub id: String,
    pub text: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct DraftRecord {
    version: u32,
    name: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
}

/// Manages document reads/writes and crash-recovery drafts on disk.
#[derive(Debug, Clone)]
pub struct FileStore {
    drafts_dir: PathBuf,
}

impl FileStore {
    pub fn new(drafts_dir: PathBuf) -> Self {
        Self { drafts_dir }
    }

    pub fn default_store() -> Self {
        let base = dirs::data_local_dir()
            .or_else(dirs::config_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::new(base.join("proofwrite").join("drafts"))
    }

    /// Reads a document file as text.
    ///
    /// UTF-8 is the canonical format. UTF-16 BOM files are decoded cleanly, and any other
    /// byte sequence falls back to ISO-8859-1 (Latin-1) rather than refusing to open.
    pub fn read(&self, path: &Path) -> io::Result<String> {
        let bytes = fs::read(path)?;
        Ok(decode_text(&bytes))
    }

    /// Writes `text` atomically to `path`.
    ///
    /// If `path` is a symlink to an existing file, writes to the resolved target so the
    /// symlink stays intact. Existing file permissions are preserved on Unix.
    pub fn write(&self, path: &Path, text: &str) -> io::Result<()> {
        let target = resolve_write_target(path)?;
        atomic_write_bytes(&target, text.as_bytes(), None)
    }

    fn draft_path(&self, id: &str) -> PathBuf {
        self.drafts_dir.join(format!("{id}.json"))
    }

    /// Saves or replaces a crash-recovery draft atomically.
    pub fn keep_draft(&self, draft: &Draft) -> io::Result<()> {
        fs::create_dir_all(&self.drafts_dir)?;
        let record = DraftRecord {
            version: 1,
            name: draft.name.clone(),
            text: draft.text.clone(),
            path: draft.path.clone(),
        };
        let payload = serde_json::to_vec(&record)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        atomic_write_bytes(&self.draft_path(&draft.id), &payload, None)
    }

    /// Removes a draft if present.
    pub fn discard_draft(&self, id: &str) {
        let _ = fs::remove_file(self.draft_path(id));
    }

    /// Loads a single draft by id.
    pub fn draft(&self, id: &str) -> Option<Draft> {
        let data = fs::read(self.draft_path(id)).ok()?;
        let record: DraftRecord = serde_json::from_slice(&data).ok()?;
        Some(Draft {
            id: id.to_string(),
            text: record.text,
            name: record.name,
            path: record.path,
        })
    }

    /// Returns all readable drafts, oldest modification time first.
    pub fn drafts(&self) -> Vec<Draft> {
        let Ok(entries) = fs::read_dir(&self.drafts_dir) else {
            return Vec::new();
        };
        let mut dated: Vec<(PathBuf, SystemTime)> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
            .map(|p| {
                let modified = fs::metadata(&p)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                (p, modified)
            })
            .collect();
        dated.sort_by_key(|(_, time)| *time);
        dated
            .into_iter()
            .filter_map(|(path, _)| {
                let stem = path.file_stem()?.to_str()?;
                self.draft(stem)
            })
            .collect()
    }
}

/// Decodes UTF-8, UTF-16 (with BOM), or falls back to Latin-1.
pub fn decode_text(bytes: &[u8]) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    if bytes.len() >= 2 && bytes.len() % 2 == 0 {
        if bytes[0] == 0xFF && bytes[1] == 0xFE {
            let units: Vec<u16> = bytes[2..]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            return String::from_utf16_lossy(&units);
        }
        if bytes[0] == 0xFE && bytes[1] == 0xFF {
            let units: Vec<u16> = bytes[2..]
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            return String::from_utf16_lossy(&units);
        }
    }
    bytes.iter().map(|&b| b as char).collect()
}

/// Normalizes a file path for reliable equality checks across open windows.
pub fn normalize_path(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Resolves symlinks for an existing target so writes preserve the symlink itself.
fn resolve_write_target(path: &Path) -> io::Result<PathBuf> {
    if fs::symlink_metadata(path).is_ok() {
        if let Ok(real) = fs::canonicalize(path) {
            return Ok(real);
        }
    }
    Ok(path.to_path_buf())
}

/// Writes `bytes` to a sibling temp file, fsyncs, copies existing permissions (or applies
/// `mode_override`), and atomically renames into `target`.
pub fn atomic_write_bytes(
    target: &Path,
    bytes: &[u8],
    mode_override: Option<u32>,
) -> io::Result<()> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    if !parent.as_os_str().is_empty() {
        fs::create_dir_all(parent)?;
    }

    let existing_perms = fs::metadata(target).ok().map(|m| m.permissions());

    let tmp_name = format!(".proofwrite-{}.tmp", Uuid::new_v4());
    let tmp_path = parent.join(tmp_name);

    let write_result = (|| -> io::Result<()> {
        let mut file = open_temp_file(&tmp_path, mode_override)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);

        if mode_override.is_none() {
            if let Some(perms) = existing_perms {
                let _ = fs::set_permissions(&tmp_path, perms);
            }
        }
        fs::rename(&tmp_path, target)?;
        Ok(())
    })();

    if write_result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_result
}

#[cfg(unix)]
fn open_temp_file(path: &Path, mode_override: Option<u32>) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    if let Some(mode) = mode_override {
        opts.mode(mode);
    }
    opts.open(path)
}

#[cfg(not(unix))]
fn open_temp_file(path: &Path, _mode_override: Option<u32>) -> io::Result<File> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

/// Checks whether a path has an openable text/Markdown extension.
pub fn is_openable_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| OPENABLE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;
    use tempfile::TempDir;

    #[test]
    fn reads_and_writes_utf8_atomically() {
        let dir = TempDir::new().unwrap();
        let store = FileStore::new(dir.path().join("drafts"));
        let file = dir.path().join("note.md");

        store.write(&file, "# Hello\n\nProofwrite — café.\n").unwrap();
        assert_eq!(store.read(&file).unwrap(), "# Hello\n\nProofwrite — café.\n");

        store.write(&file, "Updated text").unwrap();
        assert_eq!(store.read(&file).unwrap(), "Updated text");

        // No stray temp files left behind.
        let entries: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(entries, vec!["note.md".to_string()]);
    }

    #[test]
    fn decodes_utf16_bom_and_latin1_fallbacks() {
        // UTF-16LE with BOM for "Hi"
        let utf16le = [0xFF, 0xFE, b'H', 0x00, b'i', 0x00];
        assert_eq!(decode_text(&utf16le), "Hi");

        // UTF-16BE with BOM for "Hi"
        let utf16be = [0xFE, 0xFF, 0x00, b'H', 0x00, b'i'];
        assert_eq!(decode_text(&utf16be), "Hi");

        // Invalid UTF-8 (Latin-1 "café": 0xE9)
        let latin1 = [b'c', b'a', b'f', 0xE9];
        assert_eq!(decode_text(&latin1), "café");
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_preserves_permissions_and_symlinks() {
        use std::os::unix::fs::{symlink, PermissionsExt};

        let dir = TempDir::new().unwrap();
        let store = FileStore::new(dir.path().join("drafts"));
        let target = dir.path().join("real.md");
        let link = dir.path().join("alias.md");

        fs::write(&target, "before").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        symlink(&target, &link).unwrap();

        store.write(&link, "after").unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "after");
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o640);
    }

    #[test]
    fn drafts_persist_order_oldest_first_and_discard() {
        let dir = TempDir::new().unwrap();
        let store = FileStore::new(dir.path().join("drafts"));

        let first = Draft {
            id: "one".into(),
            text: "first draft".into(),
            name: "First".into(),
            path: Some("/tmp/first.md".into()),
        };
        store.keep_draft(&first).unwrap();
        thread::sleep(Duration::from_millis(20));

        let second = Draft {
            id: "two".into(),
            text: "second draft".into(),
            name: "Second".into(),
            path: None,
        };
        store.keep_draft(&second).unwrap();

        // Corrupt draft file should be ignored without crashing.
        fs::write(dir.path().join("drafts").join("bad.json"), b"{not json").unwrap();

        let loaded = store.drafts();
        assert_eq!(loaded, vec![first.clone(), second.clone()]);

        store.discard_draft("one");
        assert!(store.draft("one").is_none());
        assert_eq!(store.drafts(), vec![second]);
    }
}
