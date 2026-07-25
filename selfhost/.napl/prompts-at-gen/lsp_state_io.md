# The language server's read-only state shell

This module is the language server's persistent-state seam: it reads the
`.napl/` state a hover, definition, references, CodeLens, or diagnostic request
consults, and it orchestrates the staged pure classifier. It finds the workspace
root, reads the module map, loads a module's attribution, machine-layer, and IR
documents, aggregates every module's attribution tagged with its prompts, loads
the blame/mechanical context for a generated file, resolves a document path into
generated-file context, resolves the prompt-file location a reverse match points
to, and classifies one prompt's status against disk. The pure parsing, validation,
resolution, and rendering live in the generated sibling crates; this module adds
the filesystem reads around them and the YAML-to-JSON bridge. Every reader touches
the real filesystem, so it is a **read-only I/O shell**, not a pure module: it
declares no given/expect corpus, it only ever reads, and it never writes, creates,
deletes, or mutates any file. Its behavior is pinned end-to-end by the language
server's integration suite and the never-writes-state invariant.

The whole read path is written to survive bad state: a missing or corrupt file
must never fail a request. The loaders that can degrade return `None` or an empty
default rather than propagating an error, exactly as specified per function below.
The single error-carrying function is the classifier, whose `Err` is a message
string it takes unchanged from the staged classifier's stage one.

## Where this code lives

The working directory is a Cargo workspace whose root manifest is written and owned
by the toolchain. Leave it alone. Create this module as its own member crate in a
subdirectory named `lsp_state_io/`: `lsp_state_io/Cargo.toml` (package name
`lsp_state_io`) and `lsp_state_io/src/lib.rs`. Touch nothing outside
`lsp_state_io/`. Ensure `cargo test` passes from the workspace root before
finishing.

The protocol types come from the `tower-lsp-server` crate (version `0.23`, with its
`proposed` feature enabled), which you may add as a crates.io dependency: its
`ls_types` module provides the `Location` type the prompt-location reader produces.
For the YAML-to-JSON bridge add `serde_yaml` (version `0.9`) and `serde_json`
(version `1`) as crates.io dependencies: the machine-layer, attribution, and IR
documents are YAML on disk and their validators consume JSON. For any filesystem
round-trip tests the crate carries, you may add the `tempfile` crate as a
dev-dependency. Add no other external dependency beyond the declared sibling crates.

## Builds on other modules of this workspace

Use each declared sibling crate's public API; do not reimplement its types or logic,
and do not depend on any hand-written crate. Read each one's real public API from its
own source rather than assuming a signature here. The types and functions the
behavior below names are all provided by declared siblings; take each from its owning
crate, and look up and iterate the map, record, attribution, journal, and reverse
types through their own public accessors.

## The `.napl/` layout this shell reads

Every path this module reads is built by joining segments onto the workspace root.
The state tree is rooted at a `.napl` directory directly under the root. The map is
`.napl/map.json`. A module's attribution document is `.napl/attribution/{module}.yaml`.
A module's machine-layer document is `.napl/mapl/{module}{ext}`, where `{ext}` is one
of the machine-layer extensions in the order the extensions sibling gives them. A
module's IR document is `.napl/ir/{module}.yaml`. The journal is `.napl/journal.jsonl`.
A generated file's workspace-relative path is `.napl/src/{target}/{target_rel_path}`.
These path spellings are load-bearing and must be byte-exact.

## The YAML-to-JSON bridge

The attribution, machine-layer, and IR documents are stored as YAML but their
validators take JSON. Provide a private bridge that parses a raw string as a
`serde_yaml` value and converts that value to a `serde_json` value, yielding nothing
when either the YAML parse or the JSON conversion fails, so a malformed document
degrades to a skipped load rather than an error.

## The workspace root

Expose `find_workspace_root(start: &Path) -> Option<PathBuf>`: walk up the ancestor
directories of `start`, beginning at `start`'s parent (not `start` itself), and
return the first ancestor that directly contains a `.napl` directory. Return `None`
when no ancestor does.

## The map read

Expose `read_map(root: &Path) -> NaplMap`, where `NaplMap` is the map crate's map
type. Read `.napl/map.json` under `root`. When the file reads successfully, parse it
with the map crate's parser and fall back to the empty-map default when the parse
fails. When the file cannot be read at all, return the empty-map default. The server
must never fail a request over a missing or corrupt map, so this function never
returns an error.

## The attribution load

Expose `load_attribution(root: &Path, module: &str) -> Option<Attribution>`, where
`Attribution` is the attribution crate's document type. Read
`.napl/attribution/{module}.yaml` under `root`; when it cannot be read, yield `None`.
Bridge the raw YAML to JSON (yielding `None` when the bridge fails) and validate it
through the attribution crate's validator, yielding `None` when validation fails and
the validated document otherwise.

## The machine-layer load

Expose `load_ml(root: &Path, module: &str) -> Option<Ml>`, where `Ml` is the
machine-layer crate's document type. For each machine-layer extension the extensions
sibling provides, in order, try to read `.napl/mapl/{module}{ext}` under `root`. Skip
to the next extension only when that file cannot be read. On the first extension whose
file reads successfully, commit to it: bridge its raw YAML to JSON (yielding `None`
from the whole function when the bridge fails) and validate it through the
machine-layer crate's validator, returning the validated document or `None` when
validation fails. When no extension's file can be read, return `None`.

## The IR load

Expose `load_ir(root: &Path, module: &str) -> Option<Ir>`, where `Ir` is the IR
crate's document type. Read `.napl/ir/{module}.yaml` under `root`; when it cannot be
read, yield `None`. Bridge the raw YAML to JSON (yielding `None` when the bridge
fails) and validate it through the IR crate's validator, yielding `None` when
validation fails and the validated document otherwise.

## The attribution sources aggregate

Expose `load_attribution_sources(root: &Path, map: &NaplMap) -> Vec<AttributionSource>`,
where `AttributionSource` is the reverse crate's attribution-source record. List the
entries of the `.napl/attribution` directory under `root`; when that directory cannot
be listed, return an empty vector. From the readable entries, keep only those file
names whose extension is exactly `yaml`, then sort those names in ascending order.
For each name in that sorted order, derive the module by removing exactly one
trailing `.yaml` suffix from the name (a single-suffix removal that strips the final
five characters, never a repeated strip: a name ending in `.yaml.yaml` yields a
module name still ending in `.yaml`), load that module's attribution through
`load_attribution`, and skip the name when the attribution does not load. For a loaded attribution, look up
the prompt files that contribute to its module through the map crate's per-module
prompt-file lookup (keyed by the attribution's own module), and build an
`AttributionSource` carrying the attribution's module, its target, its entries, and
those prompt files. Collect these in the sorted order into the returned vector.

## The mechanical load

Expose `load_mechanical(root: &Path, info: &GeneratedPathInfo) -> Option<Mechanical>`,
where `GeneratedPathInfo` is the reverse crate's generated-path-info record and
`Mechanical` is the context crate's mechanical record. Read `.napl/journal.jsonl`
under `root`; when it cannot be read, yield `None`. Parse it with the journal crate's
raw-string reader, keeping the entries and discarding the warnings; when there are no
entries, return `None`. Build the generated file's workspace-relative path as
`.napl/src/{target}/{target_rel_path}` from the info's target and target-relative
path, and take that file's history through the journal crate's per-file history
helper over the entries; when the history is empty, return `None`. Read the file at
that workspace-relative path under `root`; when it cannot be read, yield `None`.
Compute the blame lines through the blame crate's per-file blame computer over the
history and that content. Build the prompt-diff-by-generation table by mapping each
history entry to a pair of its generation number and a clone of its prompt-diff
string. Return a `Mechanical` carrying the blame lines and that table.

## The generated context resolution

Expose `resolve_generated_context(root: &Path, doc_path: &Path) -> Option<GeneratedContext>`,
where `GeneratedContext` is the context crate's generated-file context record.
Compute the document's workspace-relative path through the context crate's `rel_to`
against `root`, and recognize it as a generated file through the reverse crate's
generated-path parser, yielding `None` when it is not a generated file under the
generated-source tree. Read the map through `read_map` and aggregate the attribution
sources through `load_attribution_sources` over that map. Return a `GeneratedContext`
carrying the workspace-relative path, the parsed generated-path info, the map, and
the attribution sources.

## The prompt-file location

Expose `prompt_location(root: &Path, m: &ReverseMatch) -> Option<Location>`, where
`ReverseMatch` is the reverse crate's match record and `Location` is the protocol
crate's location type. Read the file at the match's prompt-file path joined onto
`root`; when it cannot be read, yield `None`. Otherwise return the location the
context crate's `prompt_location_from_text` resolves from that absolute path, the
read text, and the match.

## The drift detection

Provide a private drift sampler
`detect_drift(root: &Path, record: &PromptRecord, map: &NaplMap) -> Option<(String, String)>`,
where `PromptRecord` is the map crate's prompt record. Walk the record's per-target
records as (target name, per-target record) pairs, in their stored order. Skip a
per-target record whose unattributed flag is set to true. For each remaining
per-target record, walk its generated file paths in order: for each file path, if the
file at that path joined onto `root` does not exist, return that `(target, file path)`
pair at once as the drift. Otherwise read the file at that path (treating a read
failure as empty content), compute its content hash through the hash crate, and look
up the file's recorded hash in the map's file records; return that
`(target, file path)` pair as the drift when there is no recorded hash for that path
or the recorded hash differs from the freshly computed hash. When no per-target record
yields a drift, return `None`. The target name and file path in the returned pair are
owned clones of the record's own strings.

## The staged classification

Expose
`classify_prompt(root: &Path, rel_path: &str, raw: &str, map: &NaplMap) -> Result<PromptStatus, String>`,
where `PromptStatus` is the classifier crate's status value. This orchestration runs
the two pure classifier stages around one disk-sampled drift read, in exactly this
order:

1. Run the classifier's stage-one `prepare` over `rel_path`, `raw`, and `map`. When
   it fails, return its error message string unchanged as the `Err`.
2. Sample drift only when the prepared state's `needs_drift` query is true. When it
   is, look up the map's prompt record for `rel_path` and, when a record is present,
   run `detect_drift` over `root`, that record, and `map` to obtain the optional
   `(target, file)` drift pair; when there is no record, the drift is absent. When
   `needs_drift` is false, do not touch the disk: the drift is absent.
3. Run the classifier's stage-two `finish` over the prepared state, `rel_path`,
   `map`, and the sampled drift, and return its status as the `Ok`.

The ordering is load-bearing: `prepare` first, the drift disk read taken only under
`needs_drift`, then `finish`. Never sample drift when `needs_drift` is false, and
never read the drift files outside the record-present branch.

## Public surface and comments

`find_workspace_root`, `read_map`, `load_attribution`, `load_ml`, `load_ir`,
`load_attribution_sources`, `load_mechanical`, `resolve_generated_context`,
`prompt_location`, and `classify_prompt` are the public surface. The YAML-to-JSON
bridge and `detect_drift` are private. Any non-ASCII character the generated Rust
needs, in runtime code or tests, is written as a Rust `\u{...}` escape rather than as
a literal character. Documentation appears only as a `///` doc-comment on a public
item; where the workspace convention earns a note, that is the only form it takes.
The generated Rust carries no crate-level or module-level `//!` doc-comment anywhere,
and zero ordinary code comments: no `//` line comments and no `/* */` block comments
anywhere, in runtime code or tests, including no `//!` header on the file. The code
must be self-explanatory; every other explanation of how or why the code works is
omitted rather than written as a comment.
