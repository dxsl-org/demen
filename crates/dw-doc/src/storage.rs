//! Dual-mode `.demen` container storage: Plain UTF-8 text or deterministic Deflate ZIP container.
use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::DocError;

/// Threshold above which `StoragePolicy::Auto` writes a compressed `.demen` ZIP container (512 KiB).
pub const DEFAULT_COMPRESS_THRESHOLD: usize = 512 * 1024;

const DOCUMENT_ENTRY: &str = "document.demen";
const MANIFEST_ENTRY: &str = "manifest.json";
pub(crate) const MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StoragePolicy {
    PlainText,
    Auto { threshold_bytes: usize },
    AlwaysCompressed,
}

impl Default for StoragePolicy {
    fn default() -> Self {
        Self::Auto {
            threshold_bytes: DEFAULT_COMPRESS_THRESHOLD,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StorageMode {
    PlainText,
    CompressedZip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemenContainer {
    pub source: String,
    pub assets: BTreeMap<String, Vec<u8>>,
    pub mode: StorageMode,
}

impl DemenContainer {
    /// Creates a new plain container with no embedded assets.
    pub fn from_source(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            assets: BTreeMap::new(),
            mode: StorageMode::PlainText,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    format: String,
    version: u32,
    entry: String,
    source_sha256: String,
    assets: Vec<String>,
}

/// Opens a `.demen` file from disk, transparently handling plain UTF-8 or compressed ZIP storage.
pub fn open_file(path: &Path) -> Result<DemenContainer, DocError> {
    let bytes = fs::read(path).map_err(|source| DocError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    read_bytes(&bytes)
}

/// Decodes raw `.demen` bytes by magic-header detection (`PK\x03\x04` / `PK\x05\x06` vs UTF-8 text).
pub fn read_bytes(bytes: &[u8]) -> Result<DemenContainer, DocError> {
    if is_zip_magic(bytes) {
        read_zip_container(bytes)
    } else {
        let source = String::from_utf8(bytes.to_vec())
            .map_err(|e| DocError::InvalidContainer(format!("invalid UTF-8 source: {e}")))?;
        Ok(DemenContainer {
            source,
            assets: BTreeMap::new(),
            mode: StorageMode::PlainText,
        })
    }
}

/// Serializes a [`DemenContainer`] according to `policy` and returns `(bytes, chosen_mode)`.
pub fn write_bytes(
    container: &DemenContainer,
    policy: StoragePolicy,
) -> Result<(Vec<u8>, StorageMode), DocError> {
    let mode = select_mode(container, policy)?;
    let bytes = match mode {
        StorageMode::PlainText => container.source.as_bytes().to_vec(),
        StorageMode::CompressedZip => write_zip_container(container)?,
    };
    Ok((bytes, mode))
}

/// Atomically writes a `.demen` container to `path` and returns the effective [`StorageMode`].
pub fn save_file(
    path: &Path,
    container: &DemenContainer,
    policy: StoragePolicy,
) -> Result<StorageMode, DocError> {
    let (bytes, mode) = write_bytes(container, policy)?;
    write_atomic(path, &bytes)?;
    Ok(mode)
}

fn select_mode(
    container: &DemenContainer,
    policy: StoragePolicy,
) -> Result<StorageMode, DocError> {
    match policy {
        StoragePolicy::PlainText => {
            if !container.assets.is_empty() {
                return Err(DocError::AssetsRequireContainer);
            }
            Ok(StorageMode::PlainText)
        }
        StoragePolicy::AlwaysCompressed => Ok(StorageMode::CompressedZip),
        StoragePolicy::Auto { threshold_bytes } => {
            if !container.assets.is_empty() || container.source.len() >= threshold_bytes {
                Ok(StorageMode::CompressedZip)
            } else {
                Ok(StorageMode::PlainText)
            }
        }
    }
}

fn is_zip_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06")
}

pub(crate) fn validate_entry_path(name: &str) -> Result<String, DocError> {
    if name.is_empty() || name.starts_with('/') || name.contains('\\') || name.contains('\0') {
        return Err(DocError::InvalidContainer(format!(
            "unsafe zip entry path: `{name}`"
        )));
    }
    let parts: Vec<&str> = name.split('/').collect();
    if parts.iter().any(|p| *p == ".." || *p == ".") {
        return Err(DocError::InvalidContainer(format!(
            "path traversal in zip entry: `{name}`"
        )));
    }
    if name.as_bytes().get(1) == Some(&b':') {
        return Err(DocError::InvalidContainer(format!(
            "drive-qualified zip entry path: `{name}`"
        )));
    }
    Ok(name.to_owned())
}

fn read_zip_container(bytes: &[u8]) -> Result<DemenContainer, DocError> {
    let zip_err = |e: zip::result::ZipError| DocError::Zip(e.to_string());
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(zip_err)?;
    let mut source_opt: Option<String> = None;
    let mut assets = BTreeMap::new();

    for idx in 0..archive.len() {
        let file = archive.by_index(idx).map_err(zip_err)?;
        let name = validate_entry_path(file.name())?;
        if file.is_dir() {
            continue;
        }
        if file.size() > MAX_ENTRY_BYTES {
            return Err(DocError::InvalidContainer(format!(
                "entry `{name}` exceeds max size ({MAX_ENTRY_BYTES} bytes)"
            )));
        }
        let mut buf = Vec::new();
        file.take(MAX_ENTRY_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| DocError::InvalidContainer(format!("failed reading `{name}`: {e}")))?;
        if buf.len() as u64 > MAX_ENTRY_BYTES {
            return Err(DocError::InvalidContainer(format!(
                "entry `{name}` exceeds max size ({MAX_ENTRY_BYTES} bytes)"
            )));
        }

        if name == DOCUMENT_ENTRY {
            let text = String::from_utf8(buf).map_err(|e| {
                DocError::InvalidContainer(format!("`{DOCUMENT_ENTRY}` is not valid UTF-8: {e}"))
            })?;
            source_opt = Some(text);
        } else if name == MANIFEST_ENTRY {
            let _manifest: Manifest = serde_json::from_slice(&buf).map_err(|e| {
                DocError::InvalidContainer(format!("invalid `{MANIFEST_ENTRY}`: {e}"))
            })?;
        } else if name.starts_with("assets/") {
            assets.insert(name, buf);
        }
    }

    let source = source_opt.ok_or_else(|| {
        DocError::InvalidContainer(format!("missing `{DOCUMENT_ENTRY}` in compressed container"))
    })?;

    Ok(DemenContainer {
        source,
        assets,
        mode: StorageMode::CompressedZip,
    })
}

fn write_zip_container(container: &DemenContainer) -> Result<Vec<u8>, DocError> {
    let zip_err = |e: zip::result::ZipError| DocError::Zip(e.to_string());
    let io_err = |e: std::io::Error| DocError::Zip(e.to_string());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());

    let mut clean_assets = BTreeMap::new();
    for (raw_name, data) in &container.assets {
        let valid = validate_entry_path(raw_name)?;
        let normalized = if valid.starts_with("assets/") {
            valid
        } else {
            format!("assets/{valid}")
        };
        clean_assets.insert(normalized, data.as_slice());
    }

    let hash = Sha256::digest(container.source.as_bytes());
    let source_sha256 = hash.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let manifest = Manifest {
        format: "demen".to_owned(),
        version: 1,
        entry: DOCUMENT_ENTRY.to_owned(),
        source_sha256,
        assets: clean_assets.keys().cloned().collect(),
    };
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| DocError::InvalidContainer(e.to_string()))?;

    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file(MANIFEST_ENTRY, options)
        .map_err(zip_err)?;
    writer.write_all(&manifest_bytes).map_err(io_err)?;

    writer
        .start_file(DOCUMENT_ENTRY, options)
        .map_err(zip_err)?;
    writer
        .write_all(container.source.as_bytes())
        .map_err(io_err)?;

    for (name, data) in clean_assets {
        writer.start_file(name, options).map_err(zip_err)?;
        writer.write_all(data).map_err(io_err)?;
    }

    Ok(writer.finish().map_err(zip_err)?.into_inner())
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), DocError> {
    let io = |source: std::io::Error| DocError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(io)?;
    }
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let pid = std::process::id();
    let mut attempt = 0u32;
    let tmp_path = loop {
        let candidate = path.with_file_name(format!(".{file_name}.{pid}.{attempt}.tmp"));
        if !candidate.exists() {
            break candidate;
        }
        attempt += 1;
    };

    let write_res = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(io(e));
    }
    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(io(e));
    }
    Ok(())
}
