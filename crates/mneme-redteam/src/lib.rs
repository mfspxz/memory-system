//! mneme-redteam — WO-M17 adversarial acceptance suite.
//!
//! This lib target is intentionally empty. Every attack in
//! this unit lives under `tests/` (integration tests driving
//! the target crates over their real public APIs) plus one
//! kill-test writer under `src/bin/` used to SIGKILL a spine
//! mid-filing. Keeping the attacks out of the lib target
//! keeps them out of the shipped capability surface — and
//! out of the workspace guard's production-code scan, which
//! is correct: an attack string in a test fixture is data,
//! not a capability the system carries.
