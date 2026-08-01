import {describe, expect, it} from 'vitest'
import {
  joinContainedCases,
  regroupSections,
  type DocsPayload,
  type DocumentSection,
} from '../../scripts/generate-reference.ts'

const doc = (lines: [number, number]): DocsPayload => ({directive: 'docs', attrs: {}, lines, body: 'x'})

describe('regroupSections merges per-file-ref committed entries sharing a semantic span', () => {
  it('concatenates files and dedupes docs/cases across entries with identical lines', () => {
    const sections: DocumentSection[] = [
      {
        module: 'm',
        lines: [10, 20],
        docs: [doc([12, 14])],
        files: [{path: 'a.rs', claim: 'range', lines: [1, 5], head: 'h'}],
        cases: [{name: 'case one'}],
      },
      {
        module: 'm',
        lines: [10, 20],
        docs: [doc([12, 14])],
        files: [{path: 'b.rs', claim: 'range', lines: [1, 5], head: 'h'}],
        cases: [{name: 'case one'}],
      },
    ]
    const merged = regroupSections(sections)
    expect(merged).toHaveLength(1)
    expect(merged[0]?.docs).toHaveLength(1)
    expect(merged[0]?.cases).toHaveLength(1)
    expect(merged[0]?.files.map((f) => f.path)).toEqual(['b.rs', 'a.rs'].toSorted())
  })
})

describe('joinContainedCases folds nested case-only entries into their most specific enclosing docs group', () => {
  it('attaches a contained case-only group to the smallest enclosing docs-bearing group', () => {
    const sections: DocumentSection[] = [
      {module: 'm', lines: [1, 100], docs: [], files: [], cases: [{name: 'outer only case'}]},
      {module: 'm', lines: [47, 52], docs: [], files: [], cases: [{name: 'nested case'}]},
      {
        module: 'm',
        lines: [45, 55],
        docs: [doc([46, 47])],
        files: [{path: 'a.rs', claim: 'range', lines: [1, 2], head: 'h'}],
        cases: [{name: 'direct case'}],
      },
    ]
    const merged = joinContainedCases(regroupSections(sections))
    const rendered = merged.find((group) => group.docs.length > 0)
    expect(rendered?.cases.map((c) => c.name).toSorted()).toEqual(['direct case', 'nested case'])
    const outer = merged.find((group) => group.lines[0] === 1 && group.lines[1] === 100)
    expect(outer?.cases.map((c) => c.name)).toEqual(['outer only case'])
  })

  it('leaves a case-only group untouched when no docs-bearing group contains it', () => {
    const sections: DocumentSection[] = [
      {module: 'm', lines: [1, 10], docs: [], files: [], cases: [{name: 'orphan case'}]},
      {
        module: 'm',
        lines: [20, 30],
        docs: [doc([21, 22])],
        files: [{path: 'a.rs', claim: 'range', lines: [1, 2], head: 'h'}],
        cases: [],
      },
    ]
    const merged = joinContainedCases(regroupSections(sections))
    const rendered = merged.find((group) => group.docs.length > 0)
    expect(rendered?.cases).toEqual([])
    const orphan = merged.find((group) => group.lines[0] === 1 && group.lines[1] === 10)
    expect(orphan?.cases.map((c) => c.name)).toEqual(['orphan case'])
  })

  it("merges a contained group's files and stale flag into the surviving enclosing group", () => {
    const sections: DocumentSection[] = [
      {
        module: 'm',
        lines: [47, 52],
        docs: [],
        files: [{path: 'nested.rs', claim: 'range', lines: [1, 2], head: 'h'}],
        cases: [{name: 'nested case'}],
        referenceStatus: 'stale',
      },
      {
        module: 'm',
        lines: [45, 55],
        docs: [doc([46, 47])],
        files: [{path: 'a.rs', claim: 'range', lines: [1, 2], head: 'h'}],
        cases: [{name: 'direct case'}],
      },
    ]
    const merged = joinContainedCases(regroupSections(sections))
    const rendered = merged.find((group) => group.docs.length > 0)
    expect(rendered?.files.map((f) => f.path).toSorted()).toEqual(['a.rs', 'nested.rs'])
    expect(rendered?.stale).toBe(true)
  })
})
