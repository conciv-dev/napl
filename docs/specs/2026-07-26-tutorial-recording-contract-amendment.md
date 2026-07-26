# Tutorial recording contract amendment (T1 Part 2 unblocking)

Date: 2026-07-26. Status: rev 1 (Fable-authored, unreviewed). Amends: tutorial-mdx plan (design point 10's logged gap) and the T0 recording contract. Issue: #16 criteria 2-3.

## Why

The T1 executor proved the recording mechanism end to end (a scripted `napl gen` produces a complete deterministic tree) and halted honestly on three contract-level gaps: the recording harness cannot represent a `gen` edge's model responses, no real `toolchainContractVersion` exists, and the CI validator has no way to re-run deterministic stages because fixtures do not store per-edge model output. This amendment defines all three. Recording itself is sequenced AFTER the store campaign's rust-final repin — the contract version derives from it, so nothing here is buildable sooner and nothing blocks the store campaign.

## 1. Recipe gen-edge extension

`Recipe` (record-replay harness input) gains per-edge scripted responses:

- Each recorded edge that invokes the agent carries `agent: {responses: [...]}` — the ordered fake-claude responses for that edge (the same shape fake-claude's `script.json` consumes today, one array per edge instead of one global empty object).
- Each edge may carry `attribution` and `mapl` response payloads for the derivation calls, same per-edge scoping.
- The harness writes each edge's script into the fake-claude seam before running that edge, instead of the current static `{}` write (`record-replay.ts` line ~157).
- Recording a lesson = author the recipe's prompts + scripted responses once; the harness runs the real toolchain against fake-claude and captures the fixture from disk truth. Nothing in the fixture is hand-authored output.

## 2. toolchainContractVersion

- The real contract version is the rust-final binary pin: `rust-final-<first 12 hex of the pinned binary sha256>`. One source file, `tools/oxlint/napl-binary.sha256`, already single-sources the pin; the recording harness and validator derive the version string from it (no second copy).
- The synthetic fixture keeps `synthetic-0`. The validator accepts EXACTLY the version a fixture declares and enforces per-fixture: `synthetic-0` fixtures validate structurally only; `rust-final-*` fixtures additionally require the CURRENT pin to match — a repin invalidates real fixtures loudly, which is correct: recorded runs are truth about one binary.
- Coexistence policy: synthetic and real fixtures live side by side; a lesson declares which it uses; Part 2 lessons use real fixtures only.

## 3. fixtureFormatVersion 2 and the deterministic re-run

- Fixture schema bumps to `fixtureFormatVersion: 2`, adding per-edge `modelOutput` (the exact scripted responses that produced the edge, verbatim) alongside the existing captured surfaces. v1 fixtures (synthetic) remain readable; the validator dispatches on the version.
- CI deterministic re-run (criterion 3): for each v2 fixture edge, the validator replays the stored `modelOutput` through the real CLI via the same fake-claude seam and asserts the deterministic surfaces (generated tree hashes, journal patch shape, status output) byte-match the fixture. No new CLI mode is added — the fake-claude seam IS the replay mechanism; the CLI stays ignorant of recording.
- Nondeterministic surfaces (timestamps, machine-layer derivations) are excluded by the existing sanctioned-surface list; the validator asserts only the deterministic set, same discipline as conformance.

## Sequencing

rust-final repin lands (store campaign) → harness Recipe extension + validator v2 (site-lane work, no toolchain change) → record the four Part 2 lessons → criterion 3 CI wiring. #16 closes then. The T1 executor's checkpoint (`checkpoint-tutorial-t1.md`) carries the proven recording spike and per-lesson inventory for the successor.

## Non-goals

Live local-model execution in the browser (superseded by recorded runs for T1; the local-llm design remains future work), re-recording on every repin (fixtures pin the binary that recorded them; refresh is a deliberate act), storing nondeterministic surfaces.
