import {describe, expect, it} from 'vitest'
import {z} from 'zod'
import {tutorialCheckSchema, type CheckSeverity, type TutorialCheck, type WorkflowActionId} from '../src/index.ts'

const validByKind: Record<TutorialCheck['kind'], unknown> = {
  'no-diagnostic': {kind: 'no-diagnostic', id: 'a', label: 'no errors'},
  'has-diagnostic': {kind: 'has-diagnostic', id: 'a', label: 'error visible', code: 'drift'},
  'frontmatter-key': {kind: 'frontmatter-key', id: 'a', label: 'has module', key: 'module'},
  'test-count': {kind: 'test-count', id: 'a', label: 'one test', min: 1},
  'prompt-contains': {kind: 'prompt-contains', id: 'a', label: 'mentions trim', pattern: 'trim'},
  'generation-ran': {kind: 'generation-ran', id: 'a', label: 'ran'},
  'mapl-entry': {kind: 'mapl-entry', id: 'a', label: 'ambiguity', maplKind: 'ambiguity'},
  'edited-since-solve': {kind: 'edited-since-solve', id: 'a', label: 'edited'},
  'replay-node': {kind: 'replay-node', id: 'a', label: 'clean', nodeId: 'n1'},
  'replay-sequence': {kind: 'replay-sequence', id: 'a', label: 'ordered', steps: [['e1'], ['e2']]},
  'attribution-selected': {
    kind: 'attribution-selected',
    id: 'a',
    label: 'traces',
    generatedRangeId: 'g1',
    promptSentenceId: 'p1',
    genId: 'x1',
  },
  'workflow-action': {kind: 'workflow-action', id: 'a', label: 'amended', actionId: 'reconcile-amend'},
}

describe('tutorial check schema: acceptance', () => {
  for (const [kind, sample] of Object.entries(validByKind)) {
    it(`accepts a valid ${kind} check`, () => {
      const result = tutorialCheckSchema.safeParse(sample)
      expect(result.success).toBe(true)
      if (result.success) expect(result.data.kind).toBe(kind)
    })
  }

  it('accepts the optional fields of no-diagnostic', () => {
    const result = tutorialCheckSchema.safeParse({
      kind: 'no-diagnostic',
      id: 'a',
      label: 'valid frontmatter',
      code: 'frontmatter-invalid',
      severity: 'error',
    })
    expect(result.success).toBe(true)
  })

  it('accepts every frontmatter-key predicate', () => {
    const present = tutorialCheckSchema.safeParse({
      kind: 'frontmatter-key',
      id: 'a',
      label: 'l',
      key: 'm',
      present: true,
    })
    const equals = tutorialCheckSchema.safeParse({kind: 'frontmatter-key', id: 'a', label: 'l', key: 'm', equals: 'x'})
    const contains = tutorialCheckSchema.safeParse({
      kind: 'frontmatter-key',
      id: 'a',
      label: 'l',
      key: 'm',
      contains: 'x',
    })
    expect([present.success, equals.success, contains.success]).toEqual([true, true, true])
  })
})

describe('tutorial check schema: rejection', () => {
  it('rejects an unknown kind', () => {
    expect(tutorialCheckSchema.safeParse({kind: 'not-a-kind', id: 'a', label: 'l'}).success).toBe(false)
  })

  it('rejects a missing discriminator', () => {
    expect(tutorialCheckSchema.safeParse({id: 'a', label: 'l'}).success).toBe(false)
  })

  it('rejects has-diagnostic without the required code', () => {
    expect(tutorialCheckSchema.safeParse({kind: 'has-diagnostic', id: 'a', label: 'l'}).success).toBe(false)
  })

  it('rejects frontmatter-key without the required key', () => {
    expect(tutorialCheckSchema.safeParse({kind: 'frontmatter-key', id: 'a', label: 'l'}).success).toBe(false)
  })

  it('rejects test-count without min and with a non-integer min', () => {
    expect(tutorialCheckSchema.safeParse({kind: 'test-count', id: 'a', label: 'l'}).success).toBe(false)
    expect(tutorialCheckSchema.safeParse({kind: 'test-count', id: 'a', label: 'l', min: 1.5}).success).toBe(false)
  })

  it('rejects prompt-contains without a pattern', () => {
    expect(tutorialCheckSchema.safeParse({kind: 'prompt-contains', id: 'a', label: 'l'}).success).toBe(false)
  })

  it('rejects replay-node without a nodeId', () => {
    expect(tutorialCheckSchema.safeParse({kind: 'replay-node', id: 'a', label: 'l'}).success).toBe(false)
  })

  it('rejects replay-sequence with empty steps and empty groups', () => {
    expect(tutorialCheckSchema.safeParse({kind: 'replay-sequence', id: 'a', label: 'l', steps: []}).success).toBe(false)
    expect(tutorialCheckSchema.safeParse({kind: 'replay-sequence', id: 'a', label: 'l', steps: [[]]}).success).toBe(
      false,
    )
  })

  it('rejects workflow-action with an unlisted actionId', () => {
    expect(
      tutorialCheckSchema.safeParse({kind: 'workflow-action', id: 'a', label: 'l', actionId: 'delete-everything'})
        .success,
    ).toBe(false)
  })

  it('rejects a missing required label', () => {
    expect(tutorialCheckSchema.safeParse({kind: 'no-diagnostic', id: 'a'}).success).toBe(false)
  })
})

describe('tutorial check schema: runtime shape', () => {
  it('strips the build-only justification from a prompt-contains check', () => {
    const result = tutorialCheckSchema.safeParse({
      kind: 'prompt-contains',
      id: 'a',
      label: 'l',
      pattern: 'x',
      justification: 'build-only reason',
    })
    expect(result.success).toBe(true)
    if (result.success) expect('justification' in result.data).toBe(false)
  })

  it('omits an absent optional target rather than emitting undefined', () => {
    const result = tutorialCheckSchema.safeParse({kind: 'prompt-contains', id: 'a', label: 'l', pattern: 'x'})
    expect(result.success).toBe(true)
    if (result.success) expect('target' in result.data).toBe(false)
  })
})

type PreviousTutorialCheck =
  | {kind: 'no-diagnostic'; id: string; label: string; code?: string; severity?: CheckSeverity}
  | {kind: 'has-diagnostic'; id: string; label: string; code: string; severity?: CheckSeverity}
  | {
      kind: 'frontmatter-key'
      id: string
      label: string
      key: string
      present?: boolean
      equals?: string
      contains?: string
    }
  | {kind: 'test-count'; id: string; label: string; min: number}
  | {kind: 'prompt-contains'; id: string; label: string; pattern: string; target?: string}
  | {kind: 'generation-ran'; id: string; label: string; engine?: 'replay' | 'live'}
  | {kind: 'mapl-entry'; id: string; label: string; maplKind: string}
  | {kind: 'edited-since-solve'; id: string; label: string}
  | {kind: 'replay-node'; id: string; label: string; nodeId: string}
  | {kind: 'replay-sequence'; id: string; label: string; steps: string[][]}
  | {
      kind: 'attribution-selected'
      id: string
      label: string
      generatedRangeId: string
      promptSentenceId: string
      genId: string
    }
  | {kind: 'workflow-action'; id: string; label: string; actionId: WorkflowActionId}

type Equal<X, Y> = (<T>() => T extends X ? 1 : 2) extends <T>() => T extends Y ? 1 : 2 ? true : false

const expectTypeEqual = <X, Y>(_witness: Equal<X, Y>): void => {}

describe('tutorial check schema: type equivalence', () => {
  it('infers exactly the published TutorialCheck and the previous hand-written shape', () => {
    expectTypeEqual<TutorialCheck, z.infer<typeof tutorialCheckSchema>>(true)
    expectTypeEqual<TutorialCheck, PreviousTutorialCheck>(true)
    expectTypeEqual<PreviousTutorialCheck, z.infer<typeof tutorialCheckSchema>>(true)
    expect(true).toBe(true)
  })
})
