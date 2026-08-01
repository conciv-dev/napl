# Querying the store (/docs/reference/query)



Depends on: napl

Everything napl knows lives in one canonical JSON document: modules,
sections, owned files, attribution, test cases, history. `napl q`
evaluates a jq expression against that document, and `napl prompt`
builds agent context from the same tree. There is no other read
surface to learn.

## napl q [#napl-q]

`napl q` is jq over the store: same expression language, same flags,
same reflexes. The expression is required; `.` spells the whole
document explicitly.

```bash title="read the head"
$ napl q '.head'
```

```bash title="list every module"
$ napl q '.modules[].name'
```

> [!NOTE]
> Piping works by construction: any napl command's JSON output feeds
> back through an expression, as in `napl status | napl q '.pending' -`.

Pinned guarantees for this section (9):

| Guarantee                                                                                                                                                                                       | Status |
| ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------ |
| <span id="napl-q-q-accepts-the-compact-flag-as-a-synonym-of-the-default-output" className="scroll-mt-28">q accepts the compact flag as a synonym of the default output</span>                   | Pinned |
| <span id="napl-q-q-compact-composes-with-raw-output-changing-nothing" className="scroll-mt-28">q compact composes with raw output changing nothing</span>                                       | Pinned |
| <span id="napl-q-q-evaluates-a-jq-expression-over-the-document" className="scroll-mt-28">q evaluates a jq expression over the document</span>                                                   | Pinned |
| <span id="napl-q-q-evaluates-an-expression-over-stdin-when-the-input-is-a-dash" className="scroll-mt-28">q evaluates an expression over stdin when the input is a dash</span>                   | Pinned |
| <span id="napl-q-q-raw-output-emits-string-contents-without-quotes-exactly-as-jq-dash-r" className="scroll-mt-28">q raw output emits string contents without quotes exactly as jq dash r</span> | Pinned |
| <span id="napl-q-q-refuses-impure-builtins" className="scroll-mt-28">q refuses impure builtins</span>                                                                                           | Pinned |
| <span id="napl-q-q-rejects-an-invalid-expression-without-touching-the-store" className="scroll-mt-28">q rejects an invalid expression without touching the store</span>                         | Pinned |
| <span id="napl-q-q-without-an-expression-is-a-usage-error-teaching-the-explicit-dot" className="scroll-mt-28">q without an expression is a usage error teaching the explicit dot</span>         | Pinned |
| <span id="napl-q-the-document-serves-a-heading-outline-with-body-line-numbers" className="scroll-mt-28">the document serves a heading outline with body line numbers</span>                     | Pinned |
