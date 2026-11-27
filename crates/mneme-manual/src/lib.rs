//! mneme-manual — the manual layer of the memory system.
//!
//! Doctrine: an agent does not carry memory of everything — it
//! knows how to read the manual. Manuals are procedural memory
//! in the estate's universal format (Manual Forge / SupDox,
//! `manualforge/SPEC.md` is the format law): Law-of-Root
//! numbered sections, each addressable (`1`, `1.5.3`), one
//! graph behind every view.
//!
//! This crate does three things:
//! 1. **INDEX** — scan roots for forged manuals (`MANUAL.md`
//!    files whose first heading carries address `1`) and build
//!    a catalog: manual id, title, subject, section map
//!    (address → heading), source path, sha256 of the file.
//!    The catalog is data in the memory system's own store.
//! 2. **RESOLVE** — given a job string, return the matching
//!    manual's sections in the universal format, re-read from
//!    the source file and hash-verified against the catalog —
//!    or a typed [`ResolveOutcome::NoManual`]. Nothing is ever
//!    fabricated: no manual, no section, no body that is not
//!    in the file on disk.
//! 3. **FETCH-AND-FORGE** — given an external docs URL and its
//!    fetched bytes, pin the source (URL + snapshot sha256),
//!    scaffold the manual in the standardized external frame
//!    (SPEC: §1 overview + docs link, §2 why we use it, §3 how
//!    we use it, §4 compatibility + version pin, §5
//!    references), and run the forge (`mf check`, `mf build`)
//!    when the binary is invocable. When it is not, the
//!    prepared job is the deliverable.
//!
//! Heading/section parsing replicates `mf`'s own parser
//! exactly, so this crate reads what the forge reads.
//!
//! Boundary law: sources are read-only. Writes land only
//! inside the memory system's own store directory (catalog,
//! snapshots, forged manuals).

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

// ============ errors ============

#[derive(Debug)]
pub enum ManualError {
    Io { path: PathBuf, message: String },
    /// The source file changed after the catalog was built.
    StaleCatalog { id: String, catalog_sha256: String, disk_sha256: String },
    /// A name that cannot be a manual slug (`[a-z0-9-]` only).
    BadName(String),
    /// Fetch failed (curl missing, non-zero exit, empty body).
    FetchFailed { url: String, message: String },
    /// `mf check` rejected the forged manual.
    ForgeCheckFailed { output: String },
}

impl fmt::Display for ManualError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManualError::Io { path, message } => {
                write!(f, "io {}: {message}", path.display())
            }
            ManualError::StaleCatalog { id, catalog_sha256, disk_sha256 } => write!(
                f,
                "stale catalog for {id}: catalog sha256 {catalog_sha256}, disk sha256 {disk_sha256}"
            ),
            ManualError::BadName(n) => write!(f, "bad manual name: {n:?}"),
            ManualError::FetchFailed { url, message } => {
                write!(f, "fetch {url}: {message}")
            }
            ManualError::ForgeCheckFailed { output } => {
                write!(f, "mf check failed: {output}")
            }
        }
    }
}

impl std::error::Error for ManualError {}

fn io_err(path: &Path, e: std::io::Error) -> ManualError {
    ManualError::Io { path: path.to_path_buf(), message: e.to_string() }
}

// ============ mf-compatible parsing ============

/// `mf`'s heading rule, replicated: leading `#`s, then a
/// dotted-numeric address, then a non-empty title. Level is
/// derived from the address, not the `#` count.
fn parse_heading(line: &str) -> Option<(String, String, u8)> {
    let t = line.trim_start();
    let hashes = t.chars().take_while(|&c| c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &t[hashes..];
    let rest = rest.trim_start();
    let mut id_end = 0usize;
    for (i, c) in rest.char_indices() {
        if c.is_ascii_digit() || c == '.' {
            id_end = i + c.len_utf8();
        } else {
            break;
        }
    }
    if id_end == 0 {
        return None;
    }
    let id = rest[..id_end].trim_end_matches('.').to_string();
    if id.is_empty() || !id.chars().next().unwrap().is_ascii_digit() {
        return None;
    }
    let title = rest[id_end..].trim().to_string();
    if title.is_empty() {
        return None;
    }
    let level = (id.matches('.').count() + 1) as u8;
    Some((id, title, level))
}

/// `mf`'s xref rule, replicated: `→ 2.3`, `-> 2.3`, `§2.3`.
fn extract_xrefs(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let is_arrow = chars[i] == '→'
            || (chars[i] == '-' && i + 1 < chars.len() && chars[i + 1] == '>')
            || chars[i] == '§';
        if is_arrow {
            let mut j = if chars[i] == '-' { i + 2 } else { i + 1 };
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let mut k = j;
            while k < chars.len() && (chars[k].is_ascii_digit() || chars[k] == '.') {
                k += 1;
            }
            if k > j {
                let id: String = chars[j..k].iter().collect();
                let id = id.trim_end_matches('.').to_string();
                if !id.is_empty() && !out.contains(&id) {
                    out.push(id);
                }
            }
            i = k.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// One section in the universal format — the same shape `mf`
/// serves over its API/MCP views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub level: u8,
    pub body: String,
    pub parent: Option<String>,
    pub children: Vec<String>,
    pub xrefs: Vec<String>,
}

/// Parse a whole manual's text into sections (mf parity).
fn parse_manual(text: &str) -> Vec<Section> {
    let mut done: Vec<(String, String, u8, Vec<String>)> = Vec::new();
    let mut cur: Option<(String, String, u8, Vec<String>)> = None;
    for line in text.lines() {
        if let Some((id, title, level)) = parse_heading(line) {
            if let Some(prev) = cur.take() {
                done.push(prev);
            }
            cur = Some((id, title, level, Vec::new()));
        } else if let Some((_, _, _, body)) = cur.as_mut() {
            body.push(line.to_string());
        }
    }
    if let Some(prev) = cur.take() {
        done.push(prev);
    }
    let mut sections: Vec<Section> = done
        .into_iter()
        .map(|(id, title, level, lines)| {
            let body = lines.join("\n").trim().to_string();
            let parent = id.rfind('.').map(|p| id[..p].to_string());
            Section {
                xrefs: extract_xrefs(&body),
                id,
                title,
                level,
                body,
                parent,
                children: Vec::new(),
            }
        })
        .collect();
    let pairs: Vec<(String, String)> = sections
        .iter()
        .filter_map(|s| s.parent.clone().map(|p| (p, s.id.clone())))
        .collect();
    for (p, c) in pairs {
        if let Some(parent) = sections.iter_mut().find(|s| s.id == p) {
            parent.children.push(c);
        }
    }
    sections
}

/// The address of the file's first heading, if it parses.
/// The conformance gate: a forged manual's first heading
/// carries address `1`.
fn first_heading_address(text: &str) -> Option<String> {
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with('#') {
            return parse_heading(line).map(|(id, _, _)| id);
        }
    }
    None
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

// ============ catalog ============

/// One row of the section map: address → heading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionHead {
    pub address: String,
    pub title: String,
    pub level: u8,
}

/// One forged manual in the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualEntry {
    /// Slug from the source directory name (`mem0-manual`).
    pub id: String,
    /// Title of section `1`.
    pub title: String,
    /// Lowercased match text: id + title + section titles.
    pub subject: String,
    /// Absolute path of the source `MANUAL.md` (read-only).
    pub source_path: PathBuf,
    /// sha256 of the source file's bytes at index time.
    pub sha256: String,
    /// The section map, in file order.
    pub sections: Vec<SectionHead>,
    /// Per-section content hashes at index time (MSX-102):
    /// sha256 of each section's canonical text (heading line
    /// plus body), parallel to `sections`. The freshness
    /// check compares these against a fresh parse of the
    /// source file so a stale verdict can NAME the edited
    /// section instead of only the file. Catalogs written
    /// before MSX-102 carry no hashes: the field defaults
    /// to empty and the freshness check falls back to the
    /// whole-file hash for those entries (named as such).
    #[serde(default)]
    pub section_hashes: Vec<SectionHash>,
}

/// One section's content hash at index time (MSX-102).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionHash {
    pub address: String,
    pub sha256: String,
}

/// The canonical bytes a section hash commits to: the
/// section's address, title, and body as parsed. Any edit
/// to a section's heading or body changes its hash; edits
/// outside every section (before the first heading) change
/// only the whole-file hash.
fn section_fingerprint(s: &Section) -> String {
    let mut h = Sha256::new();
    h.update(b"mneme-manual/section/v1\n");
    h.update(s.id.as_bytes());
    h.update(b"\n");
    h.update(s.title.as_bytes());
    h.update(b"\n");
    h.update(s.body.as_bytes());
    hex::encode(h.finalize())
}

/// A `MANUAL.md` that is not a forged manual, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedManual {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catalog {
    pub manuals: Vec<ManualEntry>,
    pub skipped: Vec<SkippedManual>,
}

const CATALOG_FILE: &str = "manual-catalog.json";

fn collect_manual_files(root: &Path, out: &mut Vec<PathBuf>) {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if p.is_dir() {
                if name != "target" && name != ".git" {
                    stack.push(p);
                }
            } else if name == "MANUAL.md" {
                out.push(p);
            }
        }
    }
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

impl Catalog {
    /// Scan `roots` (plus `<store_dir>/forged` when it exists)
    /// for forged manuals, build the catalog, and persist it
    /// as data in the store. Deterministic: same files, same
    /// catalog, byte for byte.
    pub fn index(store_dir: &Path, roots: &[PathBuf]) -> Result<Catalog, ManualError> {
        let mut files = Vec::new();
        for r in roots {
            collect_manual_files(r, &mut files);
        }
        let forged = store_dir.join("forged");
        if forged.is_dir() {
            collect_manual_files(&forged, &mut files);
        }
        files.sort();
        files.dedup();

        let mut catalog = Catalog::default();
        let mut used_ids: BTreeMap<String, usize> = BTreeMap::new();
        for path in files {
            let bytes = fs::read(&path).map_err(|e| io_err(&path, e))?;
            let text = String::from_utf8_lossy(&bytes);
            match first_heading_address(&text) {
                Some(a) if a == "1" => {}
                _ => {
                    catalog.skipped.push(SkippedManual {
                        path: path.clone(),
                        reason: "first heading carries no address `1` — not a forged manual"
                            .to_string(),
                    });
                    continue;
                }
            }
            let sections = parse_manual(&text);
            if sections.is_empty() {
                catalog.skipped.push(SkippedManual {
                    path: path.clone(),
                    reason: "no numbered sections".to_string(),
                });
                continue;
            }
            let dir_name = path
                .parent()
                .and_then(|d| d.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("manual");
            let base = slugify(dir_name);
            let n = used_ids.entry(base.clone()).or_insert(0);
            *n += 1;
            let id = if *n == 1 {
                base.clone()
            } else {
                let parent = path
                    .parent()
                    .and_then(|d| d.parent())
                    .and_then(|d| d.file_name())
                    .and_then(|n| n.to_str())
                    .unwrap_or("x");
                format!("{}-{}", slugify(parent), base)
            };
            let title = sections
                .iter()
                .find(|s| s.id == "1")
                .map(|s| s.title.clone())
                .unwrap_or_else(|| sections[0].title.clone());
            let mut subject = format!("{id} {title}");
            for s in &sections {
                subject.push(' ');
                subject.push_str(&s.title);
            }
            catalog.manuals.push(ManualEntry {
                id,
                title,
                subject: subject.to_lowercase(),
                source_path: path.clone(),
                sha256: sha256_hex(&bytes),
                sections: sections
                    .iter()
                    .map(|s| SectionHead {
                        address: s.id.clone(),
                        title: s.title.clone(),
                        level: s.level,
                    })
                    .collect(),
                section_hashes: sections
                    .iter()
                    .map(|s| SectionHash {
                        address: s.id.clone(),
                        sha256: section_fingerprint(s),
                    })
                    .collect(),
            });
        }
        catalog.manuals.sort_by(|a, b| a.id.cmp(&b.id));
        catalog.save(store_dir)?;
        Ok(catalog)
    }

    pub fn save(&self, store_dir: &Path) -> Result<(), ManualError> {
        fs::create_dir_all(store_dir).map_err(|e| io_err(store_dir, e))?;
        let p = store_dir.join(CATALOG_FILE);
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| io_err(&p, std::io::Error::new(std::io::ErrorKind::Other, e)))?;
        fs::write(&p, json).map_err(|e| io_err(&p, e))?;
        Ok(())
    }

    pub fn load(store_dir: &Path) -> Result<Catalog, ManualError> {
        let p = store_dir.join(CATALOG_FILE);
        let bytes = fs::read(&p).map_err(|e| io_err(&p, e))?;
        serde_json::from_slice(&bytes)
            .map_err(|e| io_err(&p, std::io::Error::new(std::io::ErrorKind::InvalidData, e)))
    }

    /// Freshness check (MSX-102): compare every cataloged
    /// manual's recorded hashes against the source file on
    /// disk, right now. A manual is `Fresh` only when its
    /// whole-file sha256 still matches. When it does not,
    /// the verdict is `Stale` and — for catalogs carrying
    /// per-section hashes — `stale_sections` NAMES every
    /// section whose content changed, was removed, or was
    /// added since indexing. This is the check form of the
    /// refusal `resolve` already performs: resolve refuses
    /// the whole manual on any drift; this check reports
    /// the drift per manual and per section without serving
    /// any content. Read-only: writes nothing, anywhere.
    pub fn freshness_check(&self) -> Vec<FreshnessVerdict> {
        self.manuals.iter().map(freshness_of).collect()
    }

    /// Deterministic match score of a manual against job
    /// tokens. An id hit outweighs a title hit outweighs a
    /// section-title hit.
    fn score(&self, entry: &ManualEntry, tokens: &[String]) -> u32 {
        let mut score = 0;
        for t in tokens {
            if entry.id.split('-').any(|part| part == t) || entry.id == *t {
                score += 3;
            }
            if entry.title.to_lowercase().contains(t.as_str()) {
                score += 2;
            }
            let section_hits = entry
                .sections
                .iter()
                .filter(|s| s.title.to_lowercase().contains(t.as_str()))
                .count();
            score += section_hits.min(2) as u32;
        }
        score
    }

    /// Resolve a job to a manual's full sections, read fresh
    /// from the source file and verified against the catalog
    /// hash. No match → [`ResolveOutcome::NoManual`].
    pub fn resolve(&self, job: &str) -> Result<ResolveOutcome, ManualError> {
        let tokens = tokenize(job);
        let mut best: Option<(&ManualEntry, u32)> = None;
        for e in &self.manuals {
            let s = self.score(e, &tokens);
            if s == 0 {
                continue;
            }
            let better = match best {
                None => true,
                Some((be, bs)) => {
                    s > bs
                        || (s == bs && e.sections.len() > be.sections.len())
                        || (s == bs && e.sections.len() == be.sections.len() && e.id < be.id)
                }
            };
            if better {
                best = Some((e, s));
            }
        }
        let (entry, score) = match best {
            Some((e, s)) if s >= 3 => (e, s),
            _ => return Ok(ResolveOutcome::NoManual { job: job.to_string() }),
        };
        let bytes = fs::read(&entry.source_path).map_err(|e| io_err(&entry.source_path, e))?;
        let disk_sha = sha256_hex(&bytes);
        if disk_sha != entry.sha256 {
            return Err(ManualError::StaleCatalog {
                id: entry.id.clone(),
                catalog_sha256: entry.sha256.clone(),
                disk_sha256: disk_sha,
            });
        }
        let text = String::from_utf8_lossy(&bytes);
        Ok(ResolveOutcome::Found(Box::new(ResolvedManual {
            id: entry.id.clone(),
            title: entry.title.clone(),
            source_path: entry.source_path.clone(),
            sha256: entry.sha256.clone(),
            score,
            sections: parse_manual(&text),
        })))
    }
}

/// The freshness of one cataloged manual (MSX-102).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FreshnessVerdict {
    /// The source file's sha256 still equals the catalog's.
    Fresh { id: String },
    /// The source file drifted from the catalog. Names the
    /// stale sections when the catalog carries per-section
    /// hashes; `section_detail` says when it cannot.
    Stale {
        id: String,
        catalog_sha256: String,
        disk_sha256: String,
        stale_sections: Vec<String>,
        section_detail: String,
    },
    /// The source file cannot be read at all.
    Unreadable { id: String, message: String },
}

impl FreshnessVerdict {
    pub fn is_fresh(&self) -> bool {
        matches!(self, FreshnessVerdict::Fresh { .. })
    }
}

fn freshness_of(entry: &ManualEntry) -> FreshnessVerdict {
    let bytes = match fs::read(&entry.source_path) {
        Ok(b) => b,
        Err(e) => {
            return FreshnessVerdict::Unreadable {
                id: entry.id.clone(),
                message: e.to_string(),
            }
        }
    };
    let disk_sha = sha256_hex(&bytes);
    if disk_sha == entry.sha256 {
        return FreshnessVerdict::Fresh { id: entry.id.clone() };
    }
    if entry.section_hashes.is_empty() {
        return FreshnessVerdict::Stale {
            id: entry.id.clone(),
            catalog_sha256: entry.sha256.clone(),
            disk_sha256: disk_sha,
            stale_sections: Vec::new(),
            section_detail:
                "catalog predates per-section hashes; whole-file drift only".to_string(),
        };
    }
    let text = String::from_utf8_lossy(&bytes);
    let now: BTreeMap<String, String> = parse_manual(&text)
        .iter()
        .map(|s| (s.id.clone(), section_fingerprint(s)))
        .collect();
    let then: BTreeMap<String, String> = entry
        .section_hashes
        .iter()
        .map(|h| (h.address.clone(), h.sha256.clone()))
        .collect();
    let mut stale: Vec<String> = Vec::new();
    for (addr, hash) in &then {
        match now.get(addr) {
            Some(h) if h == hash => {}
            Some(_) => stale.push(format!("{addr} (edited)")),
            None => stale.push(format!("{addr} (removed)")),
        }
    }
    for addr in now.keys() {
        if !then.contains_key(addr) {
            stale.push(format!("{addr} (added)"));
        }
    }
    let detail = if stale.is_empty() {
        "drift is outside every numbered section (preamble or whitespace); \
         no section content changed"
            .to_string()
    } else {
        "sections named from per-section catalog hashes".to_string()
    };
    FreshnessVerdict::Stale {
        id: entry.id.clone(),
        catalog_sha256: entry.sha256.clone(),
        disk_sha256: disk_sha,
        stale_sections: stale,
        section_detail: detail,
    }
}

const STOPWORDS: &[&str] = &[
    "the", "a", "an", "for", "with", "how", "to", "of", "and", "or", "in", "on", "use", "using",
    "used", "do", "does", "what", "is", "it",
];

fn tokenize(job: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in job.split(|c: char| !c.is_alphanumeric()) {
        let t = raw.to_lowercase();
        if t.len() >= 3 && !STOPWORDS.contains(&t.as_str()) && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// The result of a resolve: the manual, whole, in the
/// universal format — or the honest verdict that none exists.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ResolveOutcome {
    Found(Box<ResolvedManual>),
    NoManual { job: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedManual {
    pub id: String,
    pub title: String,
    pub source_path: PathBuf,
    pub sha256: String,
    /// Deterministic match score that selected this manual.
    pub score: u32,
    pub sections: Vec<Section>,
}

impl ResolvedManual {
    pub fn section(&self, address: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.id == address)
    }
}

// ============ fetch-and-forge ============

/// The pinned forge job: what was fetched, from where, and
/// the hash that proves the snapshot is the source.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForgeJob {
    pub name: String,
    pub source_url: String,
    pub snapshot_path: PathBuf,
    pub snapshot_sha256: String,
    pub manual_dir: PathBuf,
    pub manual_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ForgeOutcome {
    /// `mf check` passed and `mf build` produced the views.
    Forged { job: ForgeJob, check_line: String },
    /// No invocable forge: the prepared job is the deliverable.
    JobPrepared { job: ForgeJob },
}

/// Fetch a URL's bytes via `curl` stdout (the estate's proven
/// network-read path through the proxy). Never writes outside
/// memory: the caller pins the bytes into the store.
pub fn fetch_snapshot(url: &str) -> Result<Vec<u8>, ManualError> {
    let out = Command::new("curl")
        .args(["-sSL", "--fail", "--max-time", "60", url])
        .output()
        .map_err(|e| ManualError::FetchFailed {
            url: url.to_string(),
            message: format!("curl not invocable: {e}"),
        })?;
    if !out.status.success() {
        return Err(ManualError::FetchFailed {
            url: url.to_string(),
            message: format!(
                "curl exit {}: {}",
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        });
    }
    if out.stdout.is_empty() {
        return Err(ManualError::FetchFailed {
            url: url.to_string(),
            message: "empty body".to_string(),
        });
    }
    Ok(out.stdout)
}

/// Crude HTML → text for the §1.1 excerpt: drop tags, decode
/// the common entities, collapse whitespace per line.
fn textify(bytes: &[u8]) -> String {
    let raw = String::from_utf8_lossy(bytes);
    if !raw.contains('<') {
        return raw.to_string();
    }
    let mut out = String::new();
    let mut in_tag = false;
    for c in raw.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ => {
                if !in_tag {
                    out.push(c);
                }
            }
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// The §1.1 excerpt: bounded, and heading-neutralized so the
/// excerpt can never mint sections of its own.
fn excerpt(snapshot: &[u8], cap: usize) -> String {
    let text = textify(snapshot);
    let mut out = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let line = line.trim_start_matches('#').trim();
        if line.is_empty() {
            continue;
        }
        if out.len() + line.len() + 1 > cap {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

/// Scaffold the standardized external manual (manualforge
/// SPEC, `mf init external:<name>` frame) around a pinned
/// snapshot, then run the forge when `mf` is invocable.
pub fn forge(
    store_dir: &Path,
    name: &str,
    source_url: &str,
    snapshot: &[u8],
    mf_binary: Option<&Path>,
) -> Result<ForgeOutcome, ManualError> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(ManualError::BadName(name.to_string()));
    }
    let snapshot_sha256 = sha256_hex(snapshot);

    let snapshots_dir = store_dir.join("snapshots");
    fs::create_dir_all(&snapshots_dir).map_err(|e| io_err(&snapshots_dir, e))?;
    let snapshot_path = snapshots_dir.join(format!("{name}.snapshot"));
    fs::write(&snapshot_path, snapshot).map_err(|e| io_err(&snapshot_path, e))?;

    let manual_dir = store_dir.join("forged").join(name);
    fs::create_dir_all(&manual_dir).map_err(|e| io_err(&manual_dir, e))?;
    let manual_path = manual_dir.join("MANUAL.md");

    let ex = excerpt(snapshot, 3000);
    let manual = format!(
        "# 1 Overview\n\
         {name} — external documentation, forged into our format.\n\
         Official docs: {source_url}\n\n\
         ## 1.1 What the source says\n\
         Pinned snapshot excerpt (full bytes in the forge job, sha256 → 4):\n\n\
         {ex}\n\n\
         # 2 Why we use it\n\
         Forged on demand: a job needed a manual for {name} and none existed\n\
         in the catalog. The pinned source (→ 1.1) is the authority.\n\n\
         # 3 How we use it\n\
         Read by address, like every manual. The snapshot is the source of\n\
         truth; the live page may drift (→ 4).\n\n\
         # 4 Compatibility notes and version pin\n\
         Pinned source: {source_url}\n\
         Snapshot sha256: {snapshot_sha256}\n\n\
         # 5 References\n\
         - {source_url}\n"
    );
    fs::write(&manual_path, manual).map_err(|e| io_err(&manual_path, e))?;

    let job = ForgeJob {
        name: name.to_string(),
        source_url: source_url.to_string(),
        snapshot_path,
        snapshot_sha256,
        manual_dir: manual_dir.clone(),
        manual_path,
    };
    let job_path = manual_dir.join("FORGE-JOB.json");
    let job_json = serde_json::to_string_pretty(&job)
        .map_err(|e| io_err(&job_path, std::io::Error::new(std::io::ErrorKind::Other, e)))?;
    fs::write(&job_path, job_json).map_err(|e| io_err(&job_path, e))?;

    let mf = match mf_binary {
        Some(p) if p.is_file() => p,
        _ => return Ok(ForgeOutcome::JobPrepared { job }),
    };
    let check = Command::new(mf)
        .arg("check")
        .current_dir(&manual_dir)
        .output()
        .map_err(|e| io_err(mf, e))?;
    let check_text = format!(
        "{}{}",
        String::from_utf8_lossy(&check.stdout),
        String::from_utf8_lossy(&check.stderr)
    );
    if !check.status.success() || !check_text.contains("law holds") {
        return Err(ManualError::ForgeCheckFailed { output: check_text.trim().to_string() });
    }
    let check_line = check_text
        .lines()
        .find(|l| l.contains("law holds"))
        .unwrap_or("")
        .trim()
        .to_string();
    let build = Command::new(mf)
        .arg("build")
        .current_dir(&manual_dir)
        .output()
        .map_err(|e| io_err(mf, e))?;
    if !build.status.success() {
        return Err(ManualError::ForgeCheckFailed {
            output: format!(
                "mf build: {}{}",
                String::from_utf8_lossy(&build.stdout),
                String::from_utf8_lossy(&build.stderr)
            )
            .trim()
            .to_string(),
        });
    }
    Ok(ForgeOutcome::Forged { job, check_line })
}
