//! mneme-store CLI (MSX-127 backup/restore, MSX-136 export/import).
//!
//!   mneme-store backup --store D --archive A --manifest M
//!   mneme-store restore --archive A --manifest M --dest D
//!   mneme-store export --store D --archive A --manifest M
//!   mneme-store import --verify --archive A --manifest M --dest D --key-hex H
//!
//! `import --verify` restores, then proves the round trip:
//! the restored store's re-derived manifest sha256 equals
//! the exported manifest's, and 100% of receipt hashes in
//! the restored chain verify under the supplied key.

use mneme_spine::archive::{
    restore_archive, store_manifest_sha256, verify_store_receipts, write_archive, BACKUP_FORMAT,
    EXPORT_FORMAT,
};
use std::path::Path;
use std::process::ExitCode;

fn arg(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|s| s.as_str()).unwrap_or("");
    let need = |flag: &str| arg(&args, flag).ok_or_else(|| format!("{cmd} needs {flag}"));
    match cmd {
        "backup" | "export" => {
            let format = if cmd == "backup" { BACKUP_FORMAT } else { EXPORT_FORMAT };
            let store = need("--store")?;
            let archive = need("--archive")?;
            let manifest = need("--manifest")?;
            let rep = write_archive(Path::new(&store), Path::new(&archive), Path::new(&manifest), format)
                .map_err(|e| e.to_string())?;
            println!("format={}", rep.format);
            for s in &rep.segments {
                println!("segment {} {} {}", s.path, s.bytes, s.sha256);
            }
            println!("chain_height={}", rep.chain_height);
            println!("chain_head_seal={}", rep.chain_head_seal);
            println!("manifest_sha256={}", rep.manifest_sha256);
            Ok(())
        }
        "restore" | "import" => {
            let archive = need("--archive")?;
            let manifest = need("--manifest")?;
            let dest = need("--dest")?;
            let rep = restore_archive(Path::new(&archive), Path::new(&manifest), Path::new(&dest))
                .map_err(|e| e.to_string())?;
            println!("format={}", rep.format);
            println!("segments_restored={}", rep.segments.len());
            println!("chain_height={}", rep.chain_height);
            println!("chain_head_seal={}", rep.chain_head_seal);
            println!("manifest_sha256={}", rep.manifest_sha256);
            if cmd == "import" {
                if !args.iter().any(|a| a == "--verify") {
                    return Err("import requires --verify".into());
                }
                let rederived = store_manifest_sha256(Path::new(&dest), &rep.format)
                    .map_err(|e| e.to_string())?;
                println!("roundtrip_manifest_sha256={rederived}");
                if rederived != rep.manifest_sha256 {
                    return Err(format!(
                        "round-trip manifest mismatch: exported {}, re-derived {rederived}",
                        rep.manifest_sha256
                    ));
                }
                println!("roundtrip_manifest_match=true");
                let key_hex = need("--key-hex")?;
                let key = hex::decode(&key_hex).map_err(|e| format!("bad --key-hex: {e}"))?;
                let (verified, total) =
                    verify_store_receipts(Path::new(&dest), &key).map_err(|e| e.to_string())?;
                println!("receipts_verified={verified}/{total}");
                if total == 0 || verified != total {
                    return Err("not all receipts verified".into());
                }
                println!("receipts_verified_pct=100");
            }
            Ok(())
        }
        _ => Err(
            "usage: mneme-store <backup|restore|export|import> --store D --archive A --manifest M [--dest D] [--verify --key-hex H]"
                .into(),
        ),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
