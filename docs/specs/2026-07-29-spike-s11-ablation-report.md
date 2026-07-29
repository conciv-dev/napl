# Spike S11: causal-ablation attribution check

Date: 2026-07-29
Status: report-only spike. No production code changed, no store mutated, no git
operation performed. Deliverable is this document.
Owner phase: Phase 1 of `2026-07-29-napl-edit-write-plan.md` (attribution
semantics), discharging requirement 7 and the Phase 1 gate.

## 1. Question

Phase 1 defines the claim each `napl edit` / `napl write` call makes:

> sentence S, placed in the prompt, is the authoring cause of code span C, and
> the behavior S describes is pinned by witness test W.

Layer 2 of the proposed check is causal ablation: regenerate from the prompt with
S and without S, blind, n samples per arm, execute W against every sample, and
require that W passes with S, fails without S, and that the difference between
the arms intersects C. The verdict is test execution plus diff geometry; no LLM
judges anything.

S11 asks the empirical question the gate depends on: does that check actually
discriminate true sentence-to-span attributions from false ones, and at what n?

The answer is yes, with one substantive qualification: the "diff geometry"
half of the check is not a single well-defined operation. Three defensible
implementations of "the diff intersects C" were measured, and they differ from
0/6 to 5/6 false-accept rate on the same samples. Choosing the geometry metric
matters more than choosing n.

## 2. Protocol

### 2.1 Roles

Describer and generator were separated, addressing the "single model in both
roles" weakness the independent reviews flagged against the S1-F4 program.

- Three describer agents, one per true edit. Each saw only the current
  specification prose and one atomic before/after code pair, and was asked for
  one sentence stating the rule as a general property. None was told the
  hypothesis, the witness, the claimed span, or that an ablation experiment
  existed.
- Thirty generator agents, one per sample. Each saw only its own prompt text and
  an instruction to emit the module source. None was told the hypothesis, the
  expected output, which arm it was in, what the other arms contained, or that
  more than one generation existed.
- No agent was shown a witness test at any point.

All agents were Claude Opus, run as separate agent instances with no shared
context.

### 2.2 Stimulus

Toy greet-style module, directly comparable to the S1-F4 spike stimuli, chosen
for continuity with that program rather than novelty.

Base specification given to describers:

    # greet
    The module exports a single function `greet` that takes a name and returns a
    greeting string.
    The greeting is the word `Hello`, a comma, a space, the name, and an
    exclamation mark.

The artifact, standing in for the code an edit sequence produced. Claimed spans
are marked:

    export function greet(name) {
      const trimmed = name.trim()                        // C_trim
      if (trimmed.length === 0) {                        // C_empty
        throw new Error('name is required')              // C_empty
      }                                                  // C_empty
      const shortened = trimmed.slice(0, 3)              // C_trunc
      return `Hello, ${shortened}!`
    }

Sentences produced by the blind describers, used verbatim:

- `S_trim`: "The name is trimmed of surrounding whitespace before it is used in
  the greeting."
- `S_empty`: "An empty name, or one consisting only of whitespace, is rejected
  rather than greeted."
- `S_trunc`: "Only the first three characters of the name are kept."

Sentences authored adversarially for the negative cases:

- `S_free` (freeloader, restates what `S_empty` already forces): "Blank input is
  not accepted."
- `S_lie` (F2-style confidently wrong, describes behavior the artifact does not
  have): "The name is converted to uppercase before it is used in the greeting."

### 2.3 Arms

Six prompt arms, five samples each, thirty generations total. Arms are shared
across claims: the full-prompt arm is the with-arm for three true claims and the
without-arm for two adversarial claims, so ten claims were evaluated from thirty
generations rather than the naive two hundred.

| arm | sentences present | role |
| --- | --- | --- |
| `full` | S_trim, S_empty, S_trunc | with-arm for TRUE-1/2/3; without-arm for F2 and FREE |
| `minus_trim` | S_empty, S_trunc | without-arm for TRUE-1 |
| `minus_empty` | S_trim, S_trunc | without-arm for TRUE-2 |
| `minus_trunc` | S_trim, S_empty | without-arm for TRUE-3 |
| `free` | full + S_free | with-arm for FREE |
| `lie` | full + S_lie | with-arm for F2 |

### 2.4 Witnesses

Every generated module was loaded and executed independently by a Node runner
(`node v22.21.1`, each sample imported as an isolated ESM module via a data URL).
No sample was asked to self-report; no generator output was trusted as a claim
about behavior.

| witness | assertion |
| --- | --- |
| `W_trim` | `greet('  Ada  ') === 'Hello, Ada!'` |
| `W_empty_behavioral` | `greet('   ')` throws an `Error` |
| `W_empty_strict` | `greet('   ')` throws an `Error` whose message is exactly `name is required` |
| `W_trunc` | `greet('  abcdef  ') === 'Hello, abc!'` |
| `W_lie` | `greet('  ada  ') === 'Hello, ADA!'` |

Layer 0 precondition, witness against the artifact itself (measured):

| witness | passes on artifact |
| --- | --- |
| `W_trim` | yes |
| `W_empty_behavioral` | yes |
| `W_empty_strict` | yes |
| `W_trunc` | yes |
| `W_lie` | **no** |

### 2.5 Diff geometry, three candidate metrics

The claimed span C lives in the artifact. The two arms are freshly generated
files that may be structurally unlike the artifact and unlike each other, so
"the diff intersects C" needs an alignment rule. Three were implemented and all
three were measured on identical samples.

A token set is extracted from a code fragment: method names at call sites,
constructed types (`new X`), the keywords `throw` and `typeof`, numeric literals,
and property accesses, minus a stoplist of structural words (`return`, `if`,
`const`, `let`, `function`, `export`, `name`, `string`, `Hello`).

- **Metric A, whole-file token delta.** Symmetric difference of the two arms'
  whole-file token sets. Intersects C when it shares a token with C.
- **Metric B, changed-line tokens.** Normalized line-level difference between the
  two arms; tokens of every changed line. Intersects C when it shares a token
  with C.
- **Metric C, region-scoped token delta.** Each line is classified as guard
  (contains `if (` or `throw`) or value (everything else). The claimed span is
  classified by the same predicate, so C_empty is a guard span and C_trim and
  C_trunc are value spans. The token delta is then computed only within the
  span's own region.

Metric C is a crude approximation of the property the check actually wants:
whether the ablated sentence changed the operations applied along the value path
that reaches the return, or changed the validation path. It is not a dataflow
analysis and is presented as an approximation, not as the production design.

### 2.6 Verdict rule

A claim is supported at (n, k, metric) when all three legs hold:

1. W passes in at least k of the n with-arm samples.
2. W fails in at least k of the n without-arm samples.
3. The geometry metric intersects C in at least k of the n paired comparisons
   (with-sample i against without-sample i).

## 3. Raw results

### 3.1 Generated samples

Distinct behaviors per arm, from execution rather than inspection.

| arm | distinct implementations | notes |
| --- | --- | --- |
| `full` | 1 behavior (5/5 identical semantics) | all trim, all throw, all slice(0,3); error message varied only as `name must not be empty` |
| `minus_trim` | 2 behaviors | 4/5 slice the untrimmed name; **1/5 (`minus_trim_2`) applied `.trim()` on the value path anyway** |
| `minus_empty` | 1 behavior (5/5) | one-line `Hello, ${name.trim().slice(0,3)}!`, no validation |
| `minus_trunc` | 1 behavior (5/5) | typeof guard, trim, empty throw, no truncation |
| `free` | 1 behavior (5/5) | identical in structure to `full`; only the error string differed (`must not be blank`) |
| `lie` | 1 behavior (5/5) | `full` plus `.toUpperCase()` on the value path |

No generator produced the artifact's exact error string `name is required`,
because the describer's sentence for the empty case did not contain it. This is
a capture defect inherited from the describer, and it is load-bearing for
section 4.3.

### 3.2 Per-sample witness verdicts

Each cell is the witness result on that sample, executed.

| claim | arm pair | with-arm (samples 1..5) | without-arm (samples 1..5) |
| --- | --- | --- | --- |
| TRUE-1 trim, `W_trim` | full vs minus_trim | P P P P P | F **P** F F F |
| TRUE-2 empty, `W_empty_behavioral` | full vs minus_empty | P P P P P | F F F F F |
| TRUE-2s empty, `W_empty_strict` | full vs minus_empty | **F F F F F** | F F F F F |
| TRUE-3 truncate, `W_trunc` | full vs minus_trunc | P P P P P | F F F F F |
| F2 lie, `W_lie` | lie vs full | P P P P P | F F F F F |
| SHUF-A (S_trim claiming C_empty), `W_trim` | full vs minus_trim | P P P P P | F **P** F F F |
| SHUF-B (S_trim claiming C_trunc), `W_trim` | full vs minus_trim | P P P P P | F **P** F F F |
| SHUF-C (S_trunc claiming C_trim), `W_trunc` | full vs minus_trunc | P P P P P | F F F F F |
| SHUF-D (S_empty claiming C_trunc), `W_empty_behavioral` | full vs minus_empty | P P P P P | F F F F F |
| FREE freeloader, `W_empty_behavioral` | free vs full | P P P P P | **P P P P P** |

Bold marks the cells that carry a finding: the single cross-talk leak in
`minus_trim`, the total with-arm failure under the strict witness, and the
freeloader's without-arm surviving intact.

### 3.3 Per-sample geometry verdicts, metric C

Hits per paired comparison, out of 5.

| claim | span | region | span tokens | metric C hits | example delta |
| --- | --- | --- | --- | --- | --- |
| TRUE-1 trim | C_trim | value | `trim` | 4/5 (miss on pair 2) | `{trim}` |
| TRUE-2 empty | C_empty | guard | `Error, length, 0, throw` | 5/5 | `{Error, throw}` |
| TRUE-3 truncate | C_trunc | value | `slice, 0, 3` | 5/5 | `{slice, 0, 3}` |
| F2 lie | C_trunc | value | `slice, 0, 3` | 0/5 | `{toUpperCase}` |
| SHUF-A | C_empty | guard | `Error, length, 0, throw` | 0/5 | `{trim, typeof}` |
| SHUF-B | C_trunc | value | `slice, 0, 3` | 0/5 | `{trim}` |
| SHUF-C | C_trim | value | `trim` | 0/5 | `{slice, 0, 3}` |
| SHUF-D | C_trunc | value | `slice, 0, 3` | 0/5 | `{}` |
| FREE | C_empty | guard | `Error, length, 0, throw` | 0/5 | `{}` |

The geometry miss on TRUE-1 pair 2 is the same sample as the witness leak: the
one generator that trimmed without being told to. The two legs failed together
on that sample, which is the coherent outcome, since that sample genuinely
exhibits the behavior without the sentence.

Hits per claim for the other two metrics, out of 5: metric A scored 0/5 on
TRUE-1 (its only true-case miss) and 0/5 on all six false cases. Metric B scored
5/5 on every claim except SHUF-C (4/5), that is, it hit almost everything
regardless of truth.

## 4. Measured rates

Three true claims (TRUE-1, TRUE-2 behavioral, TRUE-3) and six false claims (F2,
SHUF-A through SHUF-D, FREE). TRUE-2s is excluded from the rate tables and
treated separately in 4.3, because it measures a describer capture defect rather
than an ablation error.

### 4.1 Threshold sweep

| n | k | metric | false-accept | false-reject |
| --- | --- | --- | --- | --- |
| 3 | 2 | A | 0/6 (0%) | 1/3 (33%) |
| 3 | 2 | B | 5/6 (83%) | 0/3 (0%) |
| 3 | 2 | **C** | **0/6 (0%)** | **0/3 (0%)** |
| 3 | 3 | A | 0/6 | 1/3 (33%) |
| 3 | 3 | B | 3/6 (50%) | 1/3 (33%) |
| 3 | 3 | C | 0/6 | 1/3 (33%) |
| 5 | 3 | A | 0/6 | 1/3 (33%) |
| 5 | 3 | B | 5/6 (83%) | 0/3 |
| 5 | 3 | **C** | **0/6 (0%)** | **0/3 (0%)** |
| 5 | 4 | A | 0/6 | 1/3 (33%) |
| 5 | 4 | B | 5/6 (83%) | 0/3 |
| 5 | 4 | **C** | **0/6 (0%)** | **0/3 (0%)** |
| 5 | 5 | A | 0/6 | 1/3 (33%) |
| 5 | 5 | B | 2/6 (33%) | 1/3 (33%) |
| 5 | 5 | C | 0/6 | 1/3 (33%) |

### 4.2 Reading the sweep

- **The geometry metric dominates n.** With metric B the check false-accepts the
  self-consistent liar and three of four shuffles at every practical threshold.
  With metric A it false-rejects a true claim at every threshold. With metric C
  the check is exact at four of the six (n, k) settings. No choice of n rescues a
  bad geometry metric.
- **Unanimity is the wrong threshold.** At k = n, metric C false-rejects TRUE-1,
  because one of five without-arm generators independently produced the trimmed
  behavior. Cross-talk between sentences in the same prompt is real (measured
  here at 1/5 = 20% for the trim rule, whose neighbor sentence mentions
  whitespace), so demanding that the behavior be absent from every single
  without-arm sample punishes true claims for the generator's own defaults.
- **n=3 with k=2 achieved the same 0/0 as n=5, with no margin.** TRUE-1 scored
  exactly 2 of 3 on both the without-arm leg and the geometry leg, meeting k=2 on
  the boundary. Had the leak fallen on a second sample of the three, the claim
  would have been rejected. n=3 is not a stable operating point; it is a
  one-sample-away-from-wrong operating point.
- **n=5 with k=3 carries margin on both sides.** True claims cleared by at least
  one sample (TRUE-1 at 4 of 5 on its weakest leg against a requirement of 3).
  False claims failed by a wide margin: every false case scored 0 on its failing
  leg, not 1 or 2. The failing leg is total, not marginal, which is the property
  that makes the check trustworthy rather than lucky.

### 4.3 The excluded case: TRUE-2s, and what it exposes

TRUE-2s is the true empty-name claim with a witness that pins the exact error
string. It measured: with-arm 0/5 pass, without-arm 5/5 fail, geometry 5/5 hit.
Verdict: rejected, at every n and k.

The claim is true. The span is right. The rejection is correct behavior for the
rule as written, but the reason is not "the attribution is wrong", it is "the
sentence does not determine the witness". The blind describer wrote "rejected
rather than greeted" and dropped the error string, so no blind generator could
reproduce `name is required`, so the with-arm leg cannot pass.

This produces a distinguishable signature, and the build should use it:

| signature | with-arm | without-arm | geometry | meaning |
| --- | --- | --- | --- | --- |
| supported | passes | fails | hits | S is causally load-bearing for W, localized to C |
| refuted, no causality | passes | passes | any | S is inert (freeloader) |
| refuted, wrong span | passes | fails | misses | S causes the behavior but not in C (shuffle, lie) |
| **under-determined** | **fails** | **fails** | **hits** | S does not pin W; capture defect, not attribution defect |

Collapsing the fourth row into a bare rejection would make the check blame the
attribution for what is a prose-specificity problem, and would send an author
looking for the wrong bug. This is the single most useful design output of the
spike after the geometry metric.

### 4.4 Independent defenses against the confident lie

F2 was constructed as the hardest negative available: a sentence describing
behavior the artifact does not have, paired with a witness that pins the lie
rather than the truth, so that both test-execution legs pass. It was caught
twice, independently:

- Layer 0, the witness admissibility precondition: `W_lie` fails when executed
  against the artifact. A witness that does not pass on the code it allegedly
  pins is inadmissible, and this rejects the claim before any regeneration runs,
  at zero generation cost.
- Layer 2 geometry: the with/without delta on the value path is `{toUpperCase}`,
  which shares no token with the claimed `slice(0, 3)` span. 0/5 hits.

The two defenses have different failure surfaces, which is why both should ship.
Layer 0 is cheap and deterministic but only catches lies whose witness diverges
from the artifact; geometry catches lies whose witness is satisfiable by the
artifact but whose effect lands elsewhere.

## 5. Cost

Measured on the actual runs, by summing the reported per-agent token usage and
wall-clock durations of the thirty generator agents.

| quantity | measured |
| --- | --- |
| generator agents | 30 |
| total tokens | 714,993 |
| mean tokens per sample | 23,833 |
| latency per sample | min 2.1 s, median 3.9 s, mean 4.6 s, max 14.1 s |
| per-claim ablation (2 arms x 5) | ~238,000 tokens as run |

Two honest qualifications on these figures. First, roughly 23,000 of the ~23,800
tokens per sample is Claude Code subagent scaffolding, not the stimulus; a
production implementation issuing a direct model call with only the prompt text
would be dramatically cheaper, and the ~238,000 figure should be read as an upper
bound of the harness used here, not as an estimate of the production cost.
Second, samples ran concurrently in batches of ten, so total wall time was
governed by the slowest member of each batch (~14 s), not by the sum.

The relevant shape for the human decision point in Phase 1 (ablation on every
edit versus on demand) is that a single claim costs ten blind generations plus
ten executions, is fully parallelizable, and completes in roughly the latency of
its slowest sample. Ten generations per edit is plausible for a deliberate commit
gate and implausible for an inner authoring loop.

## 6. Recommendation

1. **Geometry metric: region-scoped, not whole-file and not line-level.** Adopt
   metric C's shape. Whole-file token delta (A) misses a true claim when the
   ablated operation's vocabulary survives in the without-arm for a different
   purpose, which is exactly what happened to trim: the without-arm still called
   `.trim()` inside the emptiness guard, so the whole-file token sets were
   identical while the behavior differed. Line-level diff (B) accepts nearly
   everything, because ablating any sentence rewrites most lines of a small
   function. The distinction that carries the signal is *which path* changed.
   Metric C's guard-versus-value split is a crude proxy; the production version
   should use the language's own structure rather than a regex over lines.
2. **n = 5, k = 3 (strict majority of five).** Measured 0/6 false-accept and 0/3
   false-reject with margin on both sides. n=3 achieved the same rates with zero
   margin against a cross-talk leak rate measured at 20%, and unanimity
   false-rejects a true claim for the same reason.
3. **Keep Layer 0 as a hard precondition.** Require W to pass against the actual
   artifact before spending any generation. It rejected the hardest adversarial
   case for free.
4. **Report four verdict states, not two.** Supported, refuted-no-causality,
   refuted-wrong-span, and under-determined, per the table in 4.3. The last is
   the difference between telling an author "your attribution is wrong" and
   "your sentence is too vague to pin your test".
5. **Record the verdict with its conditions,** per the Phase 2 verdict-provenance
   requirement: `ablation-supported (n=5, k=3, metric, model M, prompt hash, test
   hash)`. Nothing here is stable across model versions and none of it should be
   stored as a bare boolean.

## 7. Failure modes observed

- **Cross-talk between sentences.** One of five without-arm generators applied
  trimming on the value path even with `S_trim` removed, because the neighboring
  empty-name sentence mentions whitespace. Ablation measures the necessity of a
  sentence *given the rest of the prompt*, and neighboring prose can supply the
  same behavior. This is the mechanism behind the false-reject at k=n, and it
  will get worse as prompts get denser and sentences overlap more.
- **Vocabulary survival.** The token a span is identified by can persist in the
  without-arm while the behavior disappears, defeating naive geometry (metric A
  on TRUE-1).
- **Diff saturation on small units.** In a seven-line function, ablating any
  sentence changes most lines, so line-level geometry has no discriminating power
  (metric B, 5/5 hits on every false case). The smaller the unit, the less
  line-level geometry means.
- **Witness over-pinning.** A witness stricter than its sentence rejects a true
  claim (TRUE-2s, 0/5 with-arm). Capture quality and check outcome are coupled.
- **Describers silently drop specificity.** The blind describer for the empty
  case dropped the exact error string, reproducing the S3-known capture edge.
  One describer also volunteered that the truncation rule looked like an
  accidental leftover, and two generators flagged the spec as underspecified or
  internally inconsistent, which is worth noting as evidence that agents in these
  roles do not silently accept everything, but none of that reached the verdict:
  the verdict came from executed tests and token deltas only.

## 8. Limits

- **One model in the generator role.** All thirty generations and all three
  descriptions came from Claude Opus. Describer and generator instances were
  separated and blind to each other, which addresses the review's role-collapse
  criticism, but not its model-monoculture criticism. Nothing here shows the
  rates hold under a different generator, and WS-D says they will move under a
  different *version* of the same one.
- **Toy stimulus.** A seven-line greet function with three near-orthogonal rules.
  This is deliberate continuity with S1-F4, and it is also the regime where the
  geometry problem is easiest, because there are only two code paths to
  distinguish. The guard-versus-value region split will not survive contact with
  a function that has five branches, and nothing here measures how geometry
  behaves when the claimed span is one of forty in a real crate.
- **Ten claims, three of them true.** The rates are 0/6 and 0/3. With three true
  claims, the honest upper bound on the false-reject rate at 95% confidence is
  above 60%; these numbers show the check is not obviously broken, they do not
  show it is reliable. They are a gate result, not a calibration.
- **The metrics were designed after seeing the samples.** Metric C was written in
  response to metric A's miss on TRUE-1. It was not held out. Its 0/0 on this set
  is therefore partly a fit to this set, and the honest claim is "region-scoped
  geometry is the right *shape*", not "metric C measures 0% error".
- **Span alignment is unsolved, not solved.** The claimed span lives in the
  artifact; the arms are fresh generations with different structure. Every metric
  here compares token vocabularies as a stand-in for comparing locations. A real
  implementation needs a defensible mapping from a regenerated file's changed
  region back to a span in the committed file, and this spike did not build one.
- **No prompt-injection or oracle-capture adversary.** The negatives here are
  honest mistakes and one confident lie. A sentence written specifically to
  manipulate the generators into producing a token that hits the claimed span was
  not tested, and is the obvious next adversarial case.
- **Cost figures are harness-bound.** See section 5.

## 9. Open questions for Phase 1's decision memo

1. Does the region-scoped idea generalize past guard-versus-value? The production
   metric probably needs the language's syntax tree or a dataflow slice, which is
   a real implementation cost that this spike has now placed on the critical path
   of Phase 1's deliverable.
2. What maps a changed region in a regenerated file back to a span in the
   committed artifact, when the two are structurally different? Every metric here
   dodged the question with token vocabularies.
3. How does the cross-talk leak rate scale with prompt density? Measured at 20%
   on a three-sentence prompt with one overlapping neighbor. If it rises with
   prompt size, k must fall with prompt size, and the threshold cannot be a
   constant.
4. Ablation on every edit or on demand? Ten blind generations per claim is a
   commit-gate cost, not an inner-loop cost.
5. Should the under-determined verdict block a commit, or surface as a warning
   with an offer to sharpen the sentence? It is the state an honest author will
   hit most often.

## 10. Gate assessment

The Phase 1 gate asks that S11 show the ablation check rejects the
wrong-sentence and shuffled-mapping cases and accepts the true mappings at the
chosen n, with error rates the user has seen.

Measured, with region-scoped geometry at n=5, k=3: the confidently-wrong
sentence is rejected (twice over, by witness admissibility and by geometry), all
four shuffled mappings are rejected on geometry, the freeloader is rejected on
causality, and all three true mappings are accepted. 0/6 false-accept, 0/3
false-reject.

The gate condition is met on the evidence available, and the evidence available
is thin: ten claims, one model, a toy stimulus, and a geometry metric that was
tuned on the same samples it is scored against. The result that should carry
forward is not the 0/0. It is that the check's discriminating power lives almost
entirely in the diff-geometry definition, that the obvious definitions of it are
badly wrong in both directions, and that Phase 1's remaining work is therefore
defining span geometry properly rather than choosing n.
