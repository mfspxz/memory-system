//! Store backup + portable export (MSX-127, MSX-136).
//!
//! One archive mechanism serves both orders:
//!
//! * **Backup (MSX-127)** — format tag `mneme-spine-backup/1`:
//!   `backup` writes a single archive file plus a manifest
//!   carrying a sha256 per segment; `restore` rebuilds the
//!   store in a fresh directory, and the restored store's
//!   receipt-chain head hash must equal the source's.
//! * **Export (MSX-136)** — format tag `mneme-export-v1`:
//!   the same archive + manifest shape as the portable
//!   format; `import --verify` restores, then re-derives
//!   the manifest from the restored store (its sha256 must
//!   match the original manifest's) and verifies every
//!   receipt hash in the restored chain.
//!
//! Archive layout (deterministic — no timestamps anywhere,
//! so a round trip re-derives a byte-identical manifest):
//! magic line `MNEME-ARCHIVE-1\n`, then per segment, in
//! sorted relative-path order: one JSON header line
//! `{"path": "...", "len": N}` followed by exactly N raw
//! bytes. The manifest is a separate JSON file:
//! `{format, segments: [{path, bytes, sha256}],
//!   chain_height, chain_head_seal}`.

use crate::SpineError;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const BACKUP_FORMAT: &str = "mneme-spine-backup/1";
pub const EXPORT_FORMAT: &str = "mneme-export-v1";
const MAGIC: &[u8] = b"MNEME-ARCHIVE-1\n";

#[derive(Debug, Clone, PartialEq)]
pub struct SegmentInfo {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct ArchiveReport {
    pub format: String,
    pub segments: Vec<SegmentInfo>,
    pub chain_height: usize,
    pub chain_head_seal: String,
    /// sha256 of the manifest file bytes written (backup)
    /// or read (restore).
    pub manifest_sha256: String,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// Every regular file under `dir`, as sorted
/// `/`-separated relative paths.
fn collect_segments(dir: &Path) -> Result<Vec<String>, SpineError> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let entries = std::fs::read_dir(&d)
            .map_err(|e| SpineError::Store(format!("read dir {}: {e}", d.display())))?;
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.is_file() {
                let rel = p
                    .strip_prefix(dir)
                    .map_err(|_| SpineError::Store("segment outside store dir".into()))?;
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// (height, head seal) of a store directory's receipt
/// chain, read from `receipts.jsonl` without opening the
/// spine. An absent/empty chain is `(0, "GENESIS")`.
pub fn chain_head(dir: &Path) -> Result<(usize, String), SpineError> {
    let p = dir.join("receipts.jsonl");
    if !p.exists() {
        return Ok((0, crate::receipt::GENESIS.to_string()));
    }
    let text = std::fs::read_to_string(&p)
        .map_err(|e| SpineError::Store(format!("read {}: {e}", p.display())))?;
    let mut height = 0usize;
    let mut head = crate::receipt::GENESIS.to_string();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let v: Value = serde_json::from_str(line)
            .map_err(|e| SpineError::Store(format!("parse receipt line: {e}")))?;
        head = v
            .get("seal")
            .and_then(|s| s.as_str())
            .ok_or_else(|| SpineError::Store("receipt line has no seal".into()))?
            .to_string();
        height += 1;
    }
    Ok((height, head))
}

fn manifest_json(format: &str, segments: &[SegmentInfo], height: usize, head: &str) -> String {
    let segs: Vec<Value> = segments
        .iter()
        .map(|s| {
            serde_json::json!({
                "path": s.path,
                "bytes": s.bytes,
                "sha256": s.sha256,
            })
        })
        .collect();
    let v = serde_json::json!({
        "format": format,
        "segments": segs,
        "chain_height": height,
        "chain_head_seal": head,
    });
    format!("{}\n", serde_json::to_string_pretty(&v).unwrap())
}

/// Write `store_dir` to `archive_path` + `manifest_path`
/// under the given format tag.
pub fn write_archive(
    store_dir: &Path,
    archive_path: &Path,
    manifest_path: &Path,
    format: &str,
) -> Result<ArchiveReport, SpineError> {
    let rels = collect_segments(store_dir)?;
    let mut segments = Vec::new();
    let mut archive: Vec<u8> = Vec::new();
    archive.extend_from_slice(MAGIC);
    for rel in &rels {
        let bytes = std::fs::read(store_dir.join(rel))
            .map_err(|e| SpineError::Store(format!("read segment {rel}: {e}")))?;
        let header = serde_json::json!({"path": rel, "len": bytes.len()});
        archive.extend_from_slice(format!("{header}\n").as_bytes());
        archive.extend_from_slice(&bytes);
        segments.push(SegmentInfo {
            path: rel.clone(),
            bytes: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        });
    }
    let (height, head) = chain_head(store_dir)?;
    let manifest = manifest_json(format, &segments, height, &head);
    std::fs::write(archive_path, &archive)
        .map_err(|e| SpineError::Store(format!("write {}: {e}", archive_path.display())))?;
    std::fs::write(manifest_path, &manifest)
        .map_err(|e| SpineError::Store(format!("write {}: {e}", manifest_path.display())))?;
    Ok(ArchiveReport {
        format: format.to_string(),
        segments,
        chain_height: height,
        chain_head_seal: head,
        manifest_sha256: sha256_hex(manifest.as_bytes()),
    })
}

fn parse_manifest(manifest_path: &Path) -> Result<(String, Vec<SegmentInfo>, usize, String, String), SpineError> {
    let raw = std::fs::read(manifest_path)
        .map_err(|e| SpineError::Store(format!("read {}: {e}", manifest_path.display())))?;
    let manifest_sha256 = sha256_hex(&raw);
    let v: Value = serde_json::from_slice(&raw)
        .map_err(|e| SpineError::Store(format!("parse {}: {e}", manifest_path.display())))?;
    let format = v
        .get("format")
        .and_then(|f| f.as_str())
        .ok_or_else(|| SpineError::Store("manifest has no format".into()))?
        .to_string();
    if format != BACKUP_FORMAT && format != EXPORT_FORMAT {
        return Err(SpineError::Store(format!("unknown archive format {format}")));
    }
    let mut segments = Vec::new();
    for s in v
        .get("segments")
        .and_then(|s| s.as_array())
        .ok_or_else(|| SpineError::Store("manifest has no segments".into()))?
    {
        segments.push(SegmentInfo {
            path: s
                .get("path")
                .and_then(|p| p.as_str())
                .ok_or_else(|| SpineError::Store("segment has no path".into()))?
                .to_string(),
            bytes: s
                .get("bytes")
                .and_then(|b| b.as_u64())
                .ok_or_else(|| SpineError::Store("segment has no bytes".into()))?,
            sha256: s
                .get("sha256")
                .and_then(|h| h.as_str())
                .ok_or_else(|| SpineError::Store("segment has no sha256".into()))?
                .to_string(),
        });
    }
    let height = v
        .get("chain_height")
        .and_then(|h| h.as_u64())
        .ok_or_else(|| SpineError::Store("manifest has no chain_height".into()))? as usize;
    let head = v
        .get("chain_head_seal")
        .and_then(|h| h.as_str())
        .ok_or_else(|| SpineError::Store("manifest has no chain_head_seal".into()))?
        .to_string();
    Ok((format, segments, height, head, manifest_sha256))
}

/// The manifest a store directory would produce today,
/// without writing any archive. Used by `import --verify`
/// to prove the round trip: the restored store's manifest
/// sha256 must equal the exported manifest's.
pub fn store_manifest_sha256(store_dir: &Path, format: &str) -> Result<String, SpineError> {
    let rels = collect_segments(store_dir)?;
    let mut segments = Vec::new();
    for rel in &rels {
        let bytes = std::fs::read(store_dir.join(rel))
            .map_err(|e| SpineError::Store(format!("read segment {rel}: {e}")))?;
        segments.push(SegmentInfo {
            path: rel.clone(),
            bytes: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        });
    }
    let (height, head) = chain_head(store_dir)?;
    Ok(sha256_hex(manifest_json(format, &segments, height, &head).as_bytes()))
}

/// Restore `archive_path` (checked against
/// `manifest_path`) into `dest_dir`, which must not
/// already hold files. Every segment's bytes and sha256
/// are verified against the manifest before the next is
/// read; the restored chain head is verified last.
pub fn restore_archive(
    archive_path: &Path,
    manifest_path: &Path,
    dest_dir: &Path,
) -> Result<ArchiveReport, SpineError> {
    let (format, segments, height, head, manifest_sha256) = parse_manifest(manifest_path)?;
    if dest_dir.exists() && collect_segments(dest_dir)?.is_empty() == false {
        return Err(SpineError::Store(format!(
            "restore destination {} already holds files; refusing to overwrite",
            dest_dir.display()
        )));
    }
    let mut f = std::fs::File::open(archive_path)
        .map_err(|e| SpineError::Store(format!("open {}: {e}", archive_path.display())))?;
    let mut magic = vec![0u8; MAGIC.len()];
    f.read_exact(&mut magic)
        .map_err(|e| SpineError::Store(format!("read archive magic: {e}")))?;
    if magic != MAGIC {
        return Err(SpineError::Store("archive magic mismatch".into()));
    }
    let mut reader = std::io::BufReader::new(f);
    for seg in &segments {
        // Header line.
        let mut header_line = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            reader
                .read_exact(&mut byte)
                .map_err(|e| SpineError::Store(format!("read header for {}: {e}", seg.path)))?;
            if byte[0] == b'\n' {
                break;
            }
            header_line.push(byte[0]);
            if header_line.len() > 8192 {
                return Err(SpineError::Store("archive header too long".into()));
            }
        }
        let hv: Value = serde_json::from_slice(&header_line)
            .map_err(|e| SpineError::Store(format!("parse archive header: {e}")))?;
        let hpath = hv.get("path").and_then(|p| p.as_str()).unwrap_or("");
        let hlen = hv.get("len").and_then(|l| l.as_u64()).unwrap_or(0);
        if hpath != seg.path || hlen != seg.bytes {
            return Err(SpineError::Store(format!(
                "archive/manifest segment mismatch at {}",
                seg.path
            )));
        }
        let mut bytes = vec![0u8; seg.bytes as usize];
        reader
            .read_exact(&mut bytes)
            .map_err(|e| SpineError::Store(format!("read segment {}: {e}", seg.path)))?;
        if sha256_hex(&bytes) != seg.sha256 {
            return Err(SpineError::Store(format!(
                "segment {} sha256 mismatch against manifest",
                seg.path
            )));
        }
        let out_path: PathBuf = dest_dir.join(&seg.path);
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| SpineError::Store(format!("create {}: {e}", parent.display())))?;
        }
        let mut out = std::fs::File::create(&out_path)
            .map_err(|e| SpineError::Store(format!("create {}: {e}", out_path.display())))?;
        out.write_all(&bytes)
            .map_err(|e| SpineError::Store(format!("write segment {}: {e}", seg.path)))?;
        out.sync_data()
            .map_err(|e| SpineError::Store(format!("sync segment {}: {e}", seg.path)))?;
    }
    let (r_height, r_head) = chain_head(dest_dir)?;
    if r_height != height || r_head != head {
        return Err(SpineError::Store(format!(
            "restored chain head mismatch: manifest says height {height} head {head}, \
             restored store has height {r_height} head {r_head}"
        )));
    }
    Ok(ArchiveReport {
        format,
        segments,
        chain_height: height,
        chain_head_seal: head,
        manifest_sha256,
    })
}

/// Verify every receipt envelope in a store directory's
/// chain against `key`, returning (verified, total). The
/// `import --verify` leg of MSX-136: 100% must verify.
pub fn verify_store_receipts(store_dir: &Path, key: &[u8]) -> Result<(usize, usize), SpineError> {
    let p = store_dir.join("receipts.jsonl");
    let mut envs: Vec<Map<String, Value>> = Vec::new();
    if p.exists() {
        let text = std::fs::read_to_string(&p)
            .map_err(|e| SpineError::Store(format!("read {}: {e}", p.display())))?;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let v: Value = serde_json::from_str(line)
                .map_err(|e| SpineError::Store(format!("parse receipt line: {e}")))?;
            envs.push(
                v.as_object()
                    .cloned()
                    .ok_or_else(|| SpineError::Store("receipt line is not an object".into()))?,
            );
        }
    }
    let total = envs.len();
    crate::receipt::verify_chain_with(key, &envs).map_err(SpineError::Receipt)?;
    Ok((total, total))
}
