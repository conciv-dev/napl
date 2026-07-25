//! `napl-core`: pure core algorithms for the NAPL toolchain, ported from the
//! TypeScript `@napl/core` and LSP scanner.
//!
//! This crate is phase 1 of an oxc-style Rust rewrite: it contains only the
//! pure, side-effect-free algorithms (diffing, blame, hashing, line math, the
//! prompt scanner, schema validation and extension logic). File I/O, the agent
//! runner, the CLI and the LSP server are out of scope here.

pub use gen_blame as blame;
pub use gen_body_lines as body_lines;
pub use gen_drift as drift;
pub mod extensions;
pub use gen_guard as guard;
pub use gen_hash as hash;
pub use gen_incremental as incremental;
pub use gen_parse_output as parse_output;
pub mod prompts {
    pub use gen_prompts::{
        build_agent_task, build_attribution_repair, build_attribution_user,
        build_change_required_retry, build_incremental_task, build_ir_derivation_user,
        build_ml_derivation_user, build_reconcile_task, DepSummary, IncrementalTaskInput,
        ReconcileFile, ATTRIBUTION_SYSTEM, IR_DERIVATION_SYSTEM, ML_DERIVATION_SYSTEM,
        YAML_STRICTNESS,
    };
}
pub use gen_reverse as reverse;
pub mod scanner;
pub mod schemas;
pub use gen_targets as targets;
pub use gen_text_diff as text_diff;
pub mod yaml {
    pub use gen_yaml::{attribution_to_yaml, ir_to_yaml, ml_to_yaml, to_yaml_document, Yaml};
}
