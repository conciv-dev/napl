# Spike: local-md runtime loading — napl-grammar shiki highlighting on a Worker

Status: report-only. No production code was changed. GitHub issue #26.
Prototype, measurements, and outputs live under
`scratchpad/localmd-spike/`. All Workers ran on OS-assigned ports under
`wrangler dev` (workerd) and were killed before this report was written.

---

## 1. Context

### 1.1 What the spike had to answer

1. Prove that the real `napl-grammar` TextMate grammar can drive shiki
   highlighting **at runtime on a Cloudflare Worker** (workerd), against the
   real tutorial corpus.
2. Measure **bundle size** and **latency** with real numbers and a stated
   method.
3. Evaluate `@fumadocs/local-md` (`dynamicLoader` / `page.data.load` /
   Workers-friendliness) as the runtime content loader for tutorial content.
4. Design a **CI validation pass** that could replace the current build-time
   frontmatter gate, covering everything that gate catches today.

### 1.2 The corpus and grammar (real, from the repo)

- Grammar: `packages/napl-grammar/{napl,mapl,napl-help}.tmLanguage.json`.
  `napl.tmLanguage.json` (`source.napl`) embeds `source.yaml` (frontmatter)
  and `text.html.markdown` (body), so a runtime highlighter must also load
  `yaml` and `markdown` for correct tokenization. The repo's own
  `source.config.ts` confirms this: it loads
  `[naplLanguage, maplLanguage, naplHelpLang, 'yaml', 'markdown']`.
- Corpus: all 26 `*.napl.txt` wrapper files under
  `apps/site/content/tutorial/**/{files,solution}/`. The prototype ran against a
  5,995-byte snapshot taken at spike time; the live tree is now 6,009 bytes
  (+14) because tutorial content was edited during the spike window. Same 26
  files; the ~0.2% delta has no material effect on any measurement.
- Tutorial lessons: `apps/site/content/tutorial/*/lesson.mdx` (12 lessons).
  **All 12 lesson bodies are pure Markdown** — zero JSX, zero `import`/`export`
  (verified by scanning every body below the frontmatter). This fact is
  load-bearing for the local-md evaluation (§4).

### 1.3 How highlighting works today (build-time)

`fumadocs-mdx` compiles all content at build time. `source.config.ts` wires
shiki (`rehypeCodeOptions`) with the napl languages and the `github-light` /
`github-dark` themes. Highlighting HTML is baked into the compiled output;
nothing tokenizes at request time. The `NaplExampleFallback` component uses
fumadocs' `DynamicCodeBlock` only for non-napl source files.

### 1.4 The current build-time gate (and where it actually runs)

`apps/site/scripts/build-tutorial.ts` (invoked only via `pnpm build:tutorial`)
is the validator. **Important correction:** it is **not** wired into any
automatic gate today. The site `test` script is `validate:replay &&
verify:replay-build && check:registry && fumadocs-mdx && vitest run` — it does
**not** invoke `build:tutorial`, and a repo-wide search finds no other
automatic caller (not in `test`, not in `deploy`, not in `.github/`). So today
these guarantees run only when a developer manually runs the script. That
reframes the whole exercise: the CI design in §5 does not *replace an
inescapable gate* — it **promotes this manual validator into an enforced,
required CI check** (and extends it for runtime loading). See §5.1 and §6.

The validator is far more than a frontmatter check. It catches, per lesson:

1. **Legacy `manifest.yaml` present** → hard error (fields must live in
   `lesson.mdx` frontmatter).
2. **Frontmatter YAML parse** must succeed (fumadocs `frontmatter()`), and the
   result must satisfy `lessonFrontmatterSchema` (zod): `id` (`^[a-z0-9-]+$`),
   `part`/`order` (positive ints), `partTitle`, `objective`, `engine`
   (`none|replay|live`), `files[]` (≥1, each `{name, language:
   napl|source|mapl}`), `checks[]` (`tutorialCheckSchema` discriminated union,
   12 kinds — 8 statically evaluated + 4 replay-only), `notes?`, plus fumadocs
   `pageSchema` (`title`, `description?`).
3. **`prompt-contains` checks must carry a `justification`** string
   (`assertPromptJustifications`).
4. **Start files present** — every `manifest.files[].name` exists in `files/`.
5. **Solution files present** — every `manifest.files[].name` exists in
   `solution/`. **Scope note:** `buildStaticSolution()` runs only for
   non-replay lessons (`build-tutorial.ts:231`); replay lessons skip
   solution-directory presence *and* the self-consistency check below.
6. **Filename-collision guard** — `readDir()` (`build-tutorial.ts:163–181`)
   hard-errors when two physical files normalize to the same display name
   (e.g. `foo.napl` and `foo.napl.txt` both map to `foo.napl`). `files/` is
   read for every lesson (`build-tutorial.ts:226`); `solution/` is read only
   inside `buildStaticSolution()` (`build-tutorial.ts:262`), so its collision
   check runs for non-replay lessons only, mirroring item 5's replay skip.
7. **Solution self-consistency** (non-replay only) — the solution must **pass
   every declared check**. This runs the NAPL wasm (`initNaplWasm` +
   `parseFrontmatterDiagnostics`) over the solution prompt and evaluates each
   check kind (`no-diagnostic`, `has-diagnostic`, `frontmatter-key`,
   `test-count`, `prompt-contains`, `generation-ran`, `mapl-entry`,
   `edited-since-solve`). A solution that fails its own check is a build error
   ("cannot ship a self-contradictory lesson").
8. **Replay lessons** (`engine: replay`) — require ≥1 check; load
   `replay/fixture.json` + `replay/trace.json`; validate with
   `validateReplayLesson` + `makeReplayDerive` (NAPL wasm diagnostics).
9. **Duplicate lesson `id`** across lessons → error.
10. **Replay fixture integrity** (`validateReplayFixtures`) — content-address
    every node (`hashTree(node.tree) === node.nodeId`) and validate against
    `REQUIRED_CONTRACT_VERSION` (`validateFixture`), for both content fixtures
    and preview fixtures.
11. **Emits generated artifacts**: `src/fixtures/tutorial/<id>.json` per lesson
    and `src/lib/tutorial-index.gen.ts`.

Any CI replacement must reproduce items 1–10 (11 is a build artifact, not a
correctness gate). "Frontmatter gate" is item 2; the brief (correctly) scopes
the replacement to the whole validator.

---

## 2. Prototype architecture

Location: `scratchpad/localmd-spike/`. Node 22.21.1, pnpm 11.7.0,
`wrangler@4.114.0`, `shiki@4.3.1` (+ `@shikijs/*@4.3.1`). Isolated
`node_modules`; the repo was touched read-only (grammar + corpus copied out).

Three Workers were built and executed on workerd via `wrangler dev`:

| Worker | Purpose |
| --- | --- |
| `worker-js.js` | shiki highlighter, **JavaScript RegExp engine** (`createJavaScriptRegexEngine({forgiving:true})`) |
| `worker-onig.js` | shiki highlighter, **Oniguruma WASM engine** |
| `worker-localmd.js` | `@fumadocs/local-md` render path + `new Function` probe |

Each highlighter Worker:

- Bundles the three napl grammars (with the repo's `aliases` / `name`
  massaging from `packages/napl-grammar/src/index.ts`) plus `@shikijs/langs/yaml`,
  `@shikijs/langs/markdown`, and both `github-light` / `github-dark` themes.
- Builds the highlighter **lazily on first request** (module-scope promise) so
  the first request measures cold setup and every later request measures warm
  steady-state — this mirrors how a Worker isolate amortizes setup across
  requests.
- On `GET /` highlights all 26 corpus files with
  `codeToHtml(code, {lang:'napl', themes:{dark,light}})`, timing setup and each
  `codeToHtml` call with `performance.now()`, and returns JSON.
- `?html=1` returns one file's HTML for correctness inspection.

Bundle sizes are the authoritative **Workers upload size** from
`wrangler deploy --dry-run --outdir` ("Total Upload … / gzip …"), not a
hand-rolled esbuild number.

---

## 3. Measurements

### 3.1 Bundle size (method: `wrangler deploy --dry-run`, Total Upload)

| Variant | Raw | gzip | Runs on Workers? |
| --- | --- | --- | --- |
| shiki **JS RegExp** engine + napl/mapl/napl-help + yaml + markdown + 2 themes | 446.2 KiB | **93.8 KiB** | ✅ yes |
| shiki **Oniguruma**, static `.wasm` module import | 804.5 KiB | 222.0 KiB | ✅ yes |
| shiki **Oniguruma**, `import('shiki/wasm')` (shiki's documented default) | 957.4 KiB | 293.1 KiB | ❌ runtime error (§3.4) |
| `@fumadocs/local-md` render (`fromSerialized` + virtual executor + `react-dom/server`) | 684.9 KiB | 123.3 KiB | ✅ yes (AST path only, §4) |

Cloudflare Worker gzip limit is 3 MiB (free) / 10 MiB (paid). Every viable
variant is comfortably under. The JS engine is the smallest by a wide margin
and carries no WASM.

### 3.2 Latency (method: `performance.now()` inside the Worker on workerd via `wrangler dev`; corroborated by `curl` wall time)

Corpus = 26 files / 5,995 bytes (spike snapshot; §1.2), highlighted to
dual-theme HTML (43,076 bytes of HTML output — **byte-identical between the two
engines on this corpus**).

| Metric | JS RegExp engine | Oniguruma (static wasm) |
| --- | --- | --- |
| Highlighter setup (engine + grammar load) | 4 ms | 3 ms |
| Cold full-corpus highlight (first request, incl. first-file JIT) | 39 ms | 40 ms |
| — slowest single file, cold (first-file JIT warmup) | 31 ms | 22 ms |
| Warm full-corpus highlight (26 files) | 4 ms | 6 ms |
| Warm mean per file | ~0.15 ms | ~0.23 ms |
| `curl` wall time, warm (incl. HTTP) | ~6.0–6.5 ms | ~7.2–7.8 ms |

Interpretation: a cold isolate pays ~4 ms setup + a one-time ~20–30 ms JIT cost
on the first `codeToHtml`, so the **first request** that highlights content
costs ~40 ms end to end; **every subsequent request** in that isolate
highlights the entire tutorial corpus in single-digit milliseconds. Per-lesson
(1–2 files) warm cost is sub-millisecond.

### 3.3 Measurement caveat — and elapsed vs. billed CPU (important)

workerd clamps `performance.now()` resolution (Spectre mitigation), so
per-file sub-millisecond figures are quantized (you see 0 ms / 1 ms buckets).
The **trustworthy** numbers are the aggregates (full-corpus setup, cold, warm)
and the independent `curl` wall-clock, which agree with them. Production edge
isolates clamp timers more aggressively than local `wrangler dev`.

**These are elapsed (wall-clock) measurements under `wrangler dev`, not billed
CPU time, and this spike did not deploy to measure billed CPU.** The two differ:
billed CPU excludes time awaiting I/O but includes actual compute, and shiki
highlighting is compute-bound. That matters because Cloudflare **Workers Free
documents a 10 ms CPU limit** per invocation (Workers Paid: up to 5 min). The
cold path — ~4 ms setup + a one-time ~20–30 ms first-`codeToHtml` JIT, ~39–40 ms
elapsed — is largely compute and **could plausibly exceed the 10 ms Free CPU
allowance on the first request in a fresh isolate.** We make **no** Free-plan
compliance claim: that requires deployed CPU metrics (`wrangler tail` /
dashboard CPU-time), which are out of scope here. Warm requests (single-digit
ms elapsed, mostly compute) are the steady state and are the number to design
around; the cold-path Free-plan risk is real and is a reason to (a) warm the
highlighter at isolate start and/or (b) cache rendered HTML so the JIT cost is
paid once, not per cold isolate (see §6). On Workers Paid the CPU budget is a
non-issue.

### 3.4 Correctness verification (not a silent fallback)

`?html=1` on `06-the-gates` produced correctly-scoped tokens, proving the napl
grammar and both embedded grammars tokenize under the JS engine:

- frontmatter keys `module` / `targets` → green (`#22863A` / dark `#85E89D`)
- YAML scalar values (`receipt`, `typescript`) → blue (`#032F62`)
- markdown `# Receipt` → bold heading color; inline `` `render` `` → code color

`forgiving: true` did **not** degrade to plaintext: the JS engine's output is
byte-for-byte identical to the Oniguruma engine's (43,076 bytes both). No shiki
warnings appeared in the dev log for either engine. Conclusion: **the pure-JS
RegExp engine shows no observed fidelity loss versus Oniguruma on the current
tutorial corpus** and needs no WASM. (This is empirical equivalence on the 26
real files, not a proof of equivalence for every construct the three grammars
accept; a broader grammar-coverage corpus was not tested.)

### 3.5 The Oniguruma Workers gotcha (empirical, scoped to this configuration)

**Tested configuration:** `shiki@4.3.1` (`@shikijs/*@4.3.1`),
`wrangler@4.114.0` (its bundled workerd), `compatibility_date` `2025-01-01`, no
extra compatibility flags for the highlighter Workers, on `wrangler dev`
(local). Under **this** configuration, shiki's documented Workers snippet —
`createOnigurumaEngine(import('shiki/wasm'))` — **failed at runtime on workerd**:

```
CompileError: WebAssembly.instantiate(): Wasm code generation disallowed by embedder
```

`shiki/wasm` passes raw bytes to `WebAssembly.instantiate()`, and this
build/config rejected that instantiate call. The path that **did** work is a
**static module import** of the binary so wrangler compiles it at deploy time:

```js
import onigModule from 'shiki/onig.wasm'
const engine = await createOnigurumaEngine(onigModule)
```

With that change the Oniguruma Worker ran (numbers above).

**Scope of the conclusion (do not over-generalize).** This is an empirical
result for the exact versions/config above, **not** a platform law. Cloudflare's
current docs describe buffer-based `WebAssembly.instantiate()` and imported Wasm
modules as supported, so the failure likely turns on *how* `shiki/wasm`
instantiates (raw bytes vs. a compiled `WebAssembly.Module`), the wrangler
bundling behavior for that import, the compatibility date/flags, or the local
`wrangler dev` build — none of which this spike varied. The safe, portable
takeaway is: **prefer the static `onig.wasm` module import** (or, better, the JS
engine, which sidesteps WASM entirely); the `import('shiki/wasm')` default is a
trap **at least under this configuration**. Confirming the exact trigger and
whether newer versions/flags accept the buffer path is an open item.

---

## 4. `@fumadocs/local-md` evaluation (v0.3.2)

### 4.1 What it is

`localMd({dir, frontmatterSchema, metaSchema, mdxOptions, rendererOptions})`
returns a fumadocs `Source` with `staticSource()` and **`dynamicSource()`**.
Each page exposes `page.data` (frontmatter + `content`) and an async
**`page.data.load()`** that compiles + renders the body on demand. The compile
step yields either an `{type:'ast'}` (Markdown) or `{type:'js'}` (MDX) result;
`fromSerialized()` (exported as `rendererFromSerialized` from
`@fumadocs/local-md/client`) rebuilds a renderer from the serialized form for a
render-at-the-edge split (compile in CI, `serialize()`, render on the Worker).

### 4.2 The Workers-critical fact: two executors

local-md ships **two** JS executors for the JS that MDX/Markdown compiles to:

- `@fumadocs/local-md/js/executor-native` — runs the compiled body with
  `new Function(...)`. Its own source comment: *"Execute JavaScript with
  `new Function()`, this is unsafe."*
- `@fumadocs/local-md/js/executor-virtual` — a hand-written ESTree AST
  interpreter (no code generation). Its own source comment: *"Execute
  JavaScript with a faked JS engine, limited features but works on workerd."*

And the decisive constraint, from `MarkdownRendererASTOptions.executor` in the
type docs: the configurable (virtual) executor is used **only for the Markdown
AST path** — *"**not used for MDX files, MDX will always use native JS
engine.**"*

So:

| Content path | Executor | Workers? |
| --- | --- | --- |
| `.md` / Markdown AST path | virtual (configurable) | ✅ works |
| `.mdx` path | native `new Function` (forced) | ❌ blocked |

### 4.3 Runtime confirmation on workerd

`worker-localmd.js` ran on workerd and returned:

```json
{
  "newFunctionProbe": {
    "newFunctionAllowed": false,
    "error": "Code generation from strings disallowed for this context"
  },
  "virtualExecutorRender": {
    "ok": true, "renderMs": 4, "htmlBytes": 1719,
    "htmlHead": "<p>Generation is not free, and it is not blind. Before the toolchain ever calls the agent, it runs a set of gates ..."
  }
}
```

- `new Function` is **blocked** on workerd (empirically) → the native MDX
  executor cannot run on Workers. Any content that takes local-md's MDX path is
  a non-starter at the edge.
- local-md's **AST path + `executorVirtual` + `react-dom/server`**
  successfully rendered a **real** tutorial lesson body (`06-the-gates`) to HTML
  on the Worker in ~4 ms.

### 4.4 Consequence for the tutorial

The 12 lesson bodies are pure Markdown (§1.2), so they are **eligible for the
AST path** and therefore Workers-compatible via the virtual executor. This is
viable **only** if the pipeline routes them through local-md's Markdown
compiler, not the MDX compiler. Two risks to design around:

1. The files are named `.mdx`. If the loader keys off extension and picks the
   MDX compiler, it forces the native executor → edge failure. The loader must
   be configured to treat these bodies as Markdown, or the corpus renamed
   to `.md`.
2. The virtual executor is a **limited** JS engine. Today's bodies use no
   expressions, but the moment a lesson body needs a real MDX component
   (`<NaplExample/>`, mermaid via `remarkMdxMermaid`, etc.) it leaves the
   Workers-safe path. The tutorial renders interactive lessons through React
   route components fed by the generated fixtures — not through MDX component
   islands in the body — so this is tractable, but it is a **standing
   constraint on lesson authoring**, and CI must enforce it (§5).

`docs/` content is out of scope here and does use mermaid/JSX; it would not
survive the virtual executor and is not a candidate for this path.

---

## 5. CI validation design (enforce + extend today's manual validator)

### 5.1 Principle (reframed — see §1.4)

`build-tutorial.ts` is **not** on any automatic critical path today; it only
runs when a developer types `pnpm build:tutorial`. So the goal here is not to
replace an inescapable gate — it is to **promote that manual validator into a
required CI check for the first time, and extend it** for runtime loading. This
is strictly a strengthening of enforcement: even if the tutorial never moves to
runtime loading, wiring this job closes an existing hole where a broken lesson
can merge because nothing runs the validator automatically. The job reuses the
exact validation logic that exists today (schema, check evaluation, NAPL wasm,
replay validators) — a repackaging, not a rewrite — plus new checks for the two
runtime-loading-specific risks (virtual executor + runtime highlighter). It
must not depend on `fumadocs-mdx` or `vite build`.

### 5.2 `validate-tutorial-content` (new CI script) — stages

**Stage A — structure & schema (covers gate items 1, 2, 3, 9)**
- Reject any `manifest.yaml`.
- Parse each `lesson.mdx` frontmatter (YAML parse must succeed) and validate
  against `lessonFrontmatterSchema`. Reuse the schema verbatim.
- Enforce `prompt-contains` `justification` (reuse `assertPromptJustifications`).
- Enforce unique lesson `id`.

**Stage B — file presence & filename-collision (covers items 4, 5, 6)**
- Every `files[].name` exists in `files/`, and in `solution/` for non-replay
  lessons (matching today's replay skip; see §1.4 item 5 scope note).
- Reject filename collisions: no two physical files in `files/` (every
  lesson), or in `solution/` for non-replay lessons (today's actual scope —
  see §1.4 item 6), may normalize to the same display name (the `.napl.txt` →
  `.napl` strip). **Reuse `readDir()` verbatim** rather than reimplementing the
  normalization, so this guarantee cannot drift from the current reader.

**Stage C — solution self-consistency (covers item 7)**
- `initNaplWasm()` once, then for each **non-replay** lesson run every declared
  check against the solution via the existing `evaluateCheck` +
  `parseFrontmatterDiagnostics`. A solution that fails its own check fails CI.
  This is the highest-value gate and is pure logic already extracted in
  `build-tutorial.ts` — lift `evaluateCheck`, `buildStaticSolution`, and the
  diagnostic matchers into a shared module imported by both the current
  validator and this CI script so they cannot drift.

**Stage D — replay integrity (covers items 8, 10)**
- For `engine: replay`: load `replay/fixture.json` + `trace.json`, run
  `validateReplayLesson` + `makeReplayDerive`.
- Run `validateReplayFixtures` (content-addressing `hashTree === nodeId`,
  `validateFixture` against `REQUIRED_CONTRACT_VERSION`) over content and
  preview fixtures.

**Stage E — runtime-render parity (new; guards the virtual-executor risk §4.4)**
- For every lesson body, run it through the **same** local-md Markdown-AST +
  `executorVirtual` render path that production will use, under Node. Assert it
  renders without throwing and without falling back to the native executor.
- Assert the body compiles as **Markdown, not MDX** (no JSX / `import` /
  `export` in the body). This is the authoring constraint from §4.4 turned into
  a gate: a lesson that would force `new Function` at the edge fails CI here,
  not in production.

**Stage F — runtime-highlight parity (new; guards the shiki-at-edge risk §3)**
- Build the runtime shiki highlighter (JS engine + napl/mapl/napl-help + yaml +
  markdown + both themes) and highlight every fenced code block language used
  across the corpus. Assert no shiki "missing grammar / unknown language"
  warning — i.e. every lang a lesson references is registered in the runtime
  highlighter. Optionally snapshot-compare output against the build-time shiki
  output to prove the runtime engine is a faithful substitute (they were
  byte-identical in this spike).

### 5.3 Wiring
- New script `apps/site/scripts/validate-tutorial-content.ts`, run as
  `pnpm validate:tutorial`, added to the site `test` script **and** as a
  required CI check on PRs that touch `apps/site/content/tutorial/**` or the
  grammar package. (Today neither `test` nor CI runs the validator at all —
  §1.4 — so this is the enforcement step that actually closes the gap.)
- Shared-logic module (Stage B reader + Stage C matchers/evaluators) imported by
  both the current `build-tutorial.ts` and the new validator during the
  transition, then the build script is retired if/when runtime loading lands
  (separate slice).
- Keep the generated-artifact emission (`tutorial-index.gen.ts`, per-lesson
  fixtures) only if runtime loading still consumes them; otherwise fold index
  generation into the dynamic source at request time and drop item 11.

### 5.4 Coverage matrix (current validator item → CI stage)

| Current validator catch (§1.4) | CI stage | Note |
| --- | --- | --- |
| 1 legacy manifest.yaml | Stage A | reproduced |
| 2 frontmatter parse + schema | Stage A | reproduced |
| 3 prompt-contains justification | Stage A | reproduced |
| 4 start files present | Stage B | reproduced |
| 5 solution files present (non-replay only) | Stage B | reproduced, same replay skip |
| 6 filename-collision guard (`readDir`; `solution/` non-replay only) | Stage B | reproduced (reuse reader), same replay skip |
| 7 solution passes own checks, NAPL wasm (non-replay only) | Stage C | reproduced |
| 8 replay lesson validation | Stage D | reproduced |
| 9 duplicate id | Stage A | reproduced |
| 10 replay fixture integrity/contract | Stage D | reproduced |
| — MDX-forces-native-eval risk | Stage E | **new** (runtime-only) |
| — runtime highlight lang coverage | Stage F | **new** (runtime-only) |

Every catch of the current validator (items 1–10) is reproduced; Stages E and F
add the two guarantees that only matter once content renders at runtime.

**One deliberately stricter point:** if a future decision extends Stage B/C to
require and self-check solutions for **replay** lessons too, that would be a
*new, stricter* guarantee than today (replay lessons currently skip both —
§1.4 items 5, 7). The matrix above intentionally mirrors today's behavior; tightening it is a separate call, not part of "reproduce the current validator."

---

## 6. Recommendation & tradeoffs

**Highlighting engine: use the shiki JavaScript RegExp engine, not Oniguruma.**
- Half the gzip bundle (93.8 KiB vs 222 KiB), no WASM, no static-import trap,
  identical output, comparable/better latency. The only reason to prefer
  Oniguruma is a grammar the JS engine can't convert — and the napl grammar
  (plus embedded yaml/markdown) converts and tokenizes with no observed fidelity
  loss on the current corpus (§3.4).

**Runtime loader: `@fumadocs/local-md` is viable for the tutorial, on the
Markdown-AST + virtual-executor path only.**
- Proven to render a real lesson on workerd. But it is viable **only** while
  lesson bodies stay pure Markdown, and **only** if the loader is configured to
  avoid the MDX compiler (which forces `new Function`, which is blocked at the
  edge). This is a genuine constraint, not a formality — it must be enforced in
  CI (Stage E).

**Tradeoffs of moving to runtime loading (informational; the switch is a
separate slice):**
- (+) Content edits don't require a site rebuild; smaller/faster build; content
  can be served/updated independently.
- (+) The warm highlighting cost is trivial at the edge (single-digit ms
  elapsed).
- (−) First-request-per-isolate pays ~40 ms elapsed (setup + one-time JIT), of
  which the compute portion **may exceed the Workers Free 10 ms CPU limit**
  (§3.3 — unverified without deployed CPU metrics). Mitigate by warming the
  highlighter on isolate start and caching rendered HTML (KV / Cache API) keyed
  by content hash so the JIT cost is paid once, not per cold isolate; on Workers
  Paid the CPU budget is a non-issue.
- (−) The validator's guarantees depend on a CI job being wired as a *required*
  check. Note this is **already true today**, not a regression introduced by
  runtime loading: `build-tutorial.ts` runs only when invoked manually (§1.4),
  so a broken lesson can merge right now. Runtime loading doesn't weaken an
  inescapable gate — there isn't one; §5 is what makes the check enforced for
  the first time (needs branch protection to be truly required).
- (−) Authoring loses MDX component islands in lesson bodies (virtual executor
  limits). Acceptable for the current tutorial shape, but a real constraint.

**Bottom line:** technically green on all four acceptance criteria — runtime
napl shiki highlighting works on a Worker (measured, elapsed; billed-CPU/Free
compliance not verified — §3.3), local-md works on a Worker for this corpus
(measured), and every guarantee of today's validator is reproducible by the CI
design in §5, which also *newly enforces* it. The decision to actually switch
is a product/ops call about the CI-enforcement + authoring constraints, and is
explicitly out of scope for this issue.

---

## 7. Open questions

1. **Extension/routing:** will the runtime loader treat `lesson.mdx` bodies as
   Markdown (virtual executor, Workers-safe) or MDX (native, blocked)? If MDX
   routing is unavoidable in local-md's API, do we rename the corpus to `.md`?
2. **Caching:** render-on-every-request vs. cache-by-content-hash (KV / Cache
   API)? The warm cost is low, but caching removes the first-request JIT cliff —
   and with it the cold-path Free-plan CPU risk (§3.3) — so it is likely worth
   it, not just an optimization.
3. **Compile split:** compile in CI + `serialize()` and only `fromSerialized`
   at the edge, or compile the Markdown on the Worker too? The former shrinks
   the Worker (drops the remark/rehype compiler) and de-risks; the latter keeps
   everything at the edge. This spike proved the `fromSerialized` edge path.
4. **`REQUIRED_CONTRACT_VERSION`** is env-driven (`synthetic-0` default). CI
   Stage D must pin the same contract version the runtime uses, or fixtures
   validated in CI could diverge from what the edge expects.
5. **Fixtures at runtime:** do interactive lessons still need the generated
   `tutorial-index.gen.ts` / per-lesson fixture JSON, or can the dynamic source
   produce them at request time? Answer decides whether item 11 survives.
6. **Theme count:** this spike loaded both `github-light` and `github-dark` to
   match the site. Dropping to one theme or using CSS variables would shave the
   bundle further if size ever matters (it currently doesn't).
7. **Billed CPU on the cold path:** deploy and read `wrangler tail` / dashboard
   CPU-time to confirm whether the ~20–30 ms first-`codeToHtml` JIT actually
   bills over the Workers Free 10 ms limit, and whether warming/caching keeps it
   under. This spike measured only local elapsed time (§3.3).
8. **Oniguruma WASM trigger:** confirm *why* `import('shiki/wasm')` failed under
   the tested config (§3.5) — raw-bytes vs. compiled-`Module` instantiate,
   wrangler bundling, compatibility date/flags — and whether a newer
   shiki/wrangler or a flag accepts the buffer path. Not blocking (the JS engine
   avoids WASM entirely), but it scopes how portable the §3.5 conclusion is.

---

## Appendix — reproduction

```
cd scratchpad/localmd-spike
# bundle size:
CLOUDFLARE_API_TOKEN=dummy npx wrangler deploy --dry-run --outdir=dist-js  -c wrangler-js.jsonc
CLOUDFLARE_API_TOKEN=dummy npx wrangler deploy --dry-run --outdir=dist-onig -c wrangler-onig.jsonc
CLOUDFLARE_API_TOKEN=dummy npx wrangler deploy --dry-run --outdir=dist-lm  -c wrangler-localmd.jsonc
# run + measure (OS-assigned port; read it from the log):
npx wrangler dev -c wrangler-js.jsonc --port 0 --inspector-port 0
curl http://localhost:<port>/           # timing JSON
curl 'http://localhost:<port>/?html=1'  # correctness (JS worker)
npx wrangler dev -c wrangler-localmd.jsonc --port 0 --inspector-port 0
curl http://localhost:<port>/           # new Function probe + virtual render
```

Files: `worker-js.js`, `worker-onig.js`, `worker-localmd.js`, `langs.js`,
`corpus.gen.js` (26 real corpus files), `lesson-hast.json` (real
`06-the-gates` body compiled to hast), `grammar/*.tmLanguage.json` (copied from
`packages/napl-grammar`).
