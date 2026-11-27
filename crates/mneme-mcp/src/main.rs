//! mneme-mcp binary: newline-delimited JSON-RPC 2.0 on
//! stdio, the estate's MCP framing (surface-mcp's shape).
//! Usage: mneme-mcp <config.json>. Startup builds the
//! server (gate grants issued, stores opened and chains
//! verified, read model rebuilt), writes the session file
//! naming each client's grant handle, then serves until
//! stdin closes. Nothing is printed to stdout except
//! protocol frames; diagnostics go to stderr.

use std::io::{BufRead, Write};

fn main() {
    let cfg_path = match std::env::args().nth(1) {
        Some(p) => p,
        None => {
            eprintln!("usage: mneme-mcp <config.json>");
            std::process::exit(2);
        }
    };
    let cfg_text = match std::fs::read_to_string(&cfg_path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("mneme-mcp: read config {cfg_path}: {e}");
            std::process::exit(2);
        }
    };
    let cfg: mneme_mcp::Config = match serde_json::from_str(&cfg_text) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("mneme-mcp: parse config: {e}");
            std::process::exit(2);
        }
    };
    let session_file = cfg.session_file.clone();
    let mut server = match mneme_mcp::Server::open(cfg) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("mneme-mcp: server open failed (fail closed): {e}");
            std::process::exit(1);
        }
    };
    let session = mneme_mcp::session_json(&server);
    if let Err(e) = std::fs::write(
        &session_file,
        serde_json::to_string_pretty(&session).unwrap(),
    ) {
        eprintln!("mneme-mcp: write session file: {e}");
        std::process::exit(1);
    }
    eprintln!("mneme-mcp: serving (session file written)");

    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let msg: serde_json::Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let resp = serde_json::json!({
                    "jsonrpc": "2.0", "id": serde_json::Value::Null,
                    "error": {"code": -32700, "message": format!("parse error: {e}")}
                });
                let _ = writeln!(stdout, "{resp}");
                let _ = stdout.flush();
                continue;
            }
        };
        if let Some(resp) = mneme_mcp::handle_message(&mut server, &msg) {
            let _ = writeln!(stdout, "{resp}");
            let _ = stdout.flush();
        }
    }
}
