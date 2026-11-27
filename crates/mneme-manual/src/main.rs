//! mneme-manual CLI — thin wrapper over the library.
//!
//!   mneme-manual index  <store-dir> <root> [root...]
//!   mneme-manual resolve <store-dir> <job words...>
//!   mneme-manual check  <store-dir>
//!   mneme-manual forge  <store-dir> <name> <url> [mf-binary]

use mneme_manual::{
    fetch_snapshot, forge, Catalog, ForgeOutcome, FreshnessVerdict, ResolveOutcome,
};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let run = match args.first().map(|s| s.as_str()) {
        Some("index") if args.len() >= 3 => {
            let store = PathBuf::from(&args[1]);
            let roots: Vec<PathBuf> = args[2..].iter().map(PathBuf::from).collect();
            Catalog::index(&store, &roots).map(|c| {
                println!(
                    "cataloged {} manuals, {} skipped",
                    c.manuals.len(),
                    c.skipped.len()
                );
                for m in &c.manuals {
                    println!("  {} — {} ({} sections)", m.id, m.title, m.sections.len());
                }
                for s in &c.skipped {
                    println!("  skipped {}: {}", s.path.display(), s.reason);
                }
            })
        }
        Some("resolve") if args.len() >= 3 => {
            let store = PathBuf::from(&args[1]);
            let job = args[2..].join(" ");
            Catalog::load(&store).and_then(|c| c.resolve(&job)).map(|o| match o {
                ResolveOutcome::Found(m) => {
                    println!("manual {} — {} (score {})", m.id, m.title, m.score);
                    for s in &m.sections {
                        println!("  {} {}", s.id, s.title);
                    }
                }
                ResolveOutcome::NoManual { job } => println!("NoManual: {job}"),
            })
        }
        Some("check") if args.len() == 2 => {
            let store = PathBuf::from(&args[1]);
            Catalog::load(&store).map(|c| {
                let verdicts = c.freshness_check();
                let mut stale = 0;
                for v in &verdicts {
                    match v {
                        FreshnessVerdict::Fresh { id } => println!("fresh {id}"),
                        FreshnessVerdict::Stale {
                            id,
                            stale_sections,
                            section_detail,
                            ..
                        } => {
                            stale += 1;
                            println!(
                                "STALE {id}: sections [{}] — {section_detail}",
                                stale_sections.join(", ")
                            );
                        }
                        FreshnessVerdict::Unreadable { id, message } => {
                            stale += 1;
                            println!("UNREADABLE {id}: {message}");
                        }
                    }
                }
                println!(
                    "check: {} manuals, {} fresh, {} not fresh",
                    verdicts.len(),
                    verdicts.len() - stale,
                    stale
                );
                if stale > 0 {
                    std::process::exit(1);
                }
            })
        }
        Some("forge") if args.len() >= 4 => {
            let store = PathBuf::from(&args[1]);
            let mf = args.get(4).map(PathBuf::from);
            fetch_snapshot(&args[3])
                .and_then(|bytes| forge(&store, &args[2], &args[3], &bytes, mf.as_deref()))
                .map(|o| match o {
                    ForgeOutcome::Forged { job, check_line } => {
                        println!("forged {}: {check_line}", job.name);
                        println!("  manual: {}", job.manual_path.display());
                        println!("  snapshot sha256: {}", job.snapshot_sha256);
                    }
                    ForgeOutcome::JobPrepared { job } => {
                        println!("job prepared for {} (no invocable mf)", job.name);
                        println!("  manual: {}", job.manual_path.display());
                        println!("  snapshot sha256: {}", job.snapshot_sha256);
                    }
                })
        }
        _ => {
            eprintln!("usage: mneme-manual index|resolve|forge ...");
            return ExitCode::from(2);
        }
    };
    match run {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
