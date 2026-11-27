//! Kill-test writer for WO-M17 attack 13 (interrupted
//! writes). Opens a spine at argv[1] and files argv[2]
//! ingest+assertion pairs in a tight loop, printing one
//! line per completed pair so the test harness can kill
//! this process mid-stream at a known op count and then
//! audit what the store looks like after SIGKILL.

use std::io::Write as _;

use mneme_raw::{NewRawRecord, SourceKind};
use mneme_spine::{AssertionInput, IngestOutcome, Spine};
use ref_graph_store::{State, Term};

fn main() {
    let dir = std::env::args().nth(1).expect("usage: rt_writer <dir> <count>");
    let count: usize = std::env::args()
        .nth(2)
        .expect("usage: rt_writer <dir> <count>")
        .parse()
        .expect("count parses");
    let key = [0x77u8; 32];
    let mut spine = Spine::open(std::path::Path::new(&dir), "rt-writer", &key)
        .expect("spine opens");
    let stdout = std::io::stdout();
    for i in 0..count {
        let text = format!(
            "Kill-test record number {i} carrying enough text to make each filing a real write."
        );
        let rec = match spine
            .ingest(
                NewRawRecord {
                    source_kind: SourceKind::Chat,
                    speaker: "rt-writer".into(),
                    session_id: "kill-test".into(),
                    ts_observed_ms: 1_000 + i as i64,
                    ts_valid_ms: None,
                    text: text.as_bytes().to_vec(),
                    provenance_ref: format!("kill-test:{i}"),
                    scope: "user".into(),
                },
                &format!("t{i}"),
            )
            .expect("ingest") {
            IngestOutcome::Stored(r) | IngestOutcome::Replay(r) => r,
        };
        spine
            .file_assertion(
                &AssertionInput {
                    subject: format!("killtest-{i}"),
                    predicate: "states".into(),
                    object: Term::literal(serde_json::json!(text)),
                    state: State::Claimed,
                    raw_id: rec.id,
                    span: format!("0..{}", text.len()),
                    valid_from_ms: Some(1_000 + i as i64),
                },
                &format!("t{i}"),
            )
            .expect("file assertion");
        let mut lock = stdout.lock();
        writeln!(lock, "op {i}").expect("progress line");
        lock.flush().expect("flush");
    }
}
