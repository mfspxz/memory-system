//! catalog_add — add one manual to an existing catalog
//! without re-indexing the world (MSX-105 landing tool).
//!
//! Usage: catalog_add <store-dir> <manual-root>
//!
//! Indexes <manual-root> into a scratch store, then merges
//! any catalog entries whose ids are not already present
//! in <store-dir>'s catalog, and saves. Existing entries
//! are carried over untouched — their recorded hashes are
//! never recomputed or rewritten by this tool.

use mneme_manual::Catalog;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("usage: catalog_add <store-dir> <manual-root>");
        std::process::exit(2);
    }
    let store = PathBuf::from(&args[0]);
    let root = PathBuf::from(&args[1]);
    let scratch = std::env::temp_dir().join(format!(
        "mneme-catalog-add-{}",
        std::process::id()
    ));
    let fresh = Catalog::index(&scratch, &[root]).expect("index the new manual");
    let mut catalog = Catalog::load(&store).expect("load existing catalog");
    let before = catalog.manuals.len();
    for m in fresh.manuals {
        if catalog.manuals.iter().any(|e| e.id == m.id) {
            println!("already cataloged: {}", m.id);
        } else {
            println!("added: {} ({} sections)", m.id, m.sections.len());
            catalog.manuals.push(m);
        }
    }
    catalog.manuals.sort_by(|a, b| a.id.cmp(&b.id));
    catalog.save(&store).expect("save merged catalog");
    println!("catalog: {before} -> {} manuals", catalog.manuals.len());
    let _ = std::fs::remove_dir_all(&scratch);
}
