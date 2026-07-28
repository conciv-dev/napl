//! NAPL: the deterministic compiler.
//!
//! One crate with two halves, kept apart by module boundary rather than by crate
//! boundary. The pure compiler — parsing, the dependency graph, slices, surface
//! extraction, receipts, the decision table, blame, lint, cost — decides
//! everything. The shell — [`cli`], [`commit`], [`disk`], [`porcelain`],
//! [`workspace`], [`authoring`] — owns the syscalls and decides nothing. The
//! byte-level contract (the envelope, the SHA-256 name, canonical JSON, trees,
//! the transaction core) belongs to `napl-store` and is used from there rather
//! than restated.
//!
//! # The two principles
//!
//! **P1, ownership.** The toolchain owns `.napl` source, the derived layer, the
//! store, and the mappings between them; every owned fact is provable from
//! content alone. There is no model invocation, no provider identifier, no
//! completion parsing, no process execution, no clock read, and no randomness
//! anywhere in this crate. Generation happens outside it: an agent session reads
//! `napl compile` output, writes candidate code, and calls `napl commit`.
//!
//! **P2, footprint scoping.** Every operation declares a read set of content
//! identities, a semantic write set of owned records, and its derived
//! projections plus physical install paths. Two operations conflict when their
//! semantic write sets overlap, or when one's accepted write changes a content
//! identity in the other's read set. Derived projections — the shared workspace
//! manifest and its member list — are never conflict-bearing: they are
//! recomputed exactly once from the winning merged head inside commit and
//! rebase.
//!
//! # What "pure" means here
//!
//! No function in the compiler half opens a file, takes a lock, reads a clock,
//! reads an environment variable, or draws a random number. Store reads arrive
//! through [`store_view::ObjectSource`]; candidate bytes arrive through
//! [`candidate::ScannedEntry`]; source text arrives as `&str`. That is the whole
//! reason two compiles of the same workspace, from different absolute paths and
//! under different locales, produce identical bytes: the ambient environment is
//! not merely ignored, it is unreachable.

// The pure compiler.
pub mod blame;
pub mod candidate;
pub mod canon;
pub mod compile;
pub mod cost;
pub mod decision;
pub mod error;
pub mod evidence;
pub mod graph;
pub mod lint;
pub mod maintenance;
pub mod objects;
pub mod paths;
pub mod receipt;
pub mod slice;
pub mod source;
pub mod store_view;
pub mod surface;
pub mod target;
pub mod textdiff;
pub mod transaction;
pub mod trees;

// The shell: the syscalls and the argument grammar.
pub mod authoring;
pub mod cli;
pub mod commit;
pub mod disk;
pub mod lsp;
pub mod mv;
pub mod porcelain;
pub mod workspace;

/// The version of the compiler contract these bytes implement.
///
/// It enters every `inputKey`, so raising it invalidates every outstanding
/// receipt rather than silently reinterpreting one.
pub const CONTRACT_VERSION: u32 = 1;
