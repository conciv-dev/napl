import {describe, expect, it} from 'vitest'
import {allPass, runCheck, runChecks, type CheckInput, type TutorialCheck} from '../src/objective-checker.ts'

const emptyInput = (): CheckInput => ({
  files: {},
  diagnostics: [],
  frontmatter: null,
  mapl: [],
  lastRun: null,
  editedSinceSolve: false,
})

const withInput = (partial: Partial<CheckInput>): CheckInput => ({
  ...emptyInput(),
  ...partial,
})

const invalidYaml = {
  message: 'invalid YAML frontmatter: mapping values are not allowed here',
  line: 0,
  severity: 'error' as const,
}

const missingFrontmatter = {
  message: 'missing YAML frontmatter: a prompt must open with a --- block',
  line: 0,
  severity: 'error' as const,
}

describe('objective checker: no-diagnostic', () => {
  it('passes when no diagnostic is present', () => {
    const check: TutorialCheck = {kind: 'no-diagnostic', id: 'a', label: 'no errors'}
    expect(runCheck(check, emptyInput()).pass).toBe(true)
  })

  it('fails when any diagnostic is present (no code)', () => {
    const check: TutorialCheck = {kind: 'no-diagnostic', id: 'a', label: 'no errors'}
    expect(runCheck(check, withInput({diagnostics: [invalidYaml]})).pass).toBe(false)
  })

  it('passes when the matching code is absent', () => {
    const check: TutorialCheck = {
      kind: 'no-diagnostic',
      id: 'a',
      label: 'valid frontmatter',
      code: 'frontmatter-invalid',
    }
    expect(runCheck(check, emptyInput()).pass).toBe(true)
  })

  it('fails when the matching code is present', () => {
    const check: TutorialCheck = {
      kind: 'no-diagnostic',
      id: 'a',
      label: 'valid frontmatter',
      code: 'frontmatter-invalid',
    }
    expect(runCheck(check, withInput({diagnostics: [invalidYaml]})).pass).toBe(false)
  })

  it('passes when a different code is present but not the targeted one', () => {
    const check: TutorialCheck = {
      kind: 'no-diagnostic',
      id: 'a',
      label: 'no drift',
      code: 'drift',
    }
    expect(runCheck(check, withInput({diagnostics: [invalidYaml]})).pass).toBe(true)
  })

  it('filters by severity', () => {
    const warn = {message: 'heads up', line: 1, severity: 'warning' as const}
    const errorOnly: TutorialCheck = {
      kind: 'no-diagnostic',
      id: 'a',
      label: 'no errors',
      severity: 'error',
    }
    expect(runCheck(errorOnly, withInput({diagnostics: [warn]})).pass).toBe(true)
    expect(runCheck(errorOnly, withInput({diagnostics: [invalidYaml]})).pass).toBe(false)
  })

  it('unqualified: rejects a deleted frontmatter (frontmatter-missing), not only invalid YAML', () => {
    const check: TutorialCheck = {kind: 'no-diagnostic', id: 'a', label: 'Frontmatter parses'}
    expect(runCheck(check, withInput({diagnostics: [missingFrontmatter]})).pass).toBe(false)
    expect(runCheck(check, withInput({diagnostics: [invalidYaml]})).pass).toBe(false)
  })
})

describe('objective checker: has-diagnostic', () => {
  it('passes when the code IS present', () => {
    const check: TutorialCheck = {
      kind: 'has-diagnostic',
      id: 'a',
      label: 'error visible',
      code: 'frontmatter-invalid',
    }
    expect(runCheck(check, withInput({diagnostics: [invalidYaml]})).pass).toBe(true)
  })

  it('fails when the code is absent', () => {
    const check: TutorialCheck = {
      kind: 'has-diagnostic',
      id: 'a',
      label: 'error visible',
      code: 'drift',
    }
    expect(runCheck(check, withInput({diagnostics: [invalidYaml]})).pass).toBe(false)
  })

  it('matches an unknown code by message substring', () => {
    const custom = {message: 'the widget exploded', line: 0, severity: 'error' as const}
    const check: TutorialCheck = {
      kind: 'has-diagnostic',
      id: 'a',
      label: 'widget error',
      code: 'widget',
    }
    expect(runCheck(check, withInput({diagnostics: [custom]})).pass).toBe(true)
  })
})

describe('objective checker: frontmatter-key', () => {
  it('present: passes when the key exists with a value', () => {
    const check: TutorialCheck = {
      kind: 'frontmatter-key',
      id: 'a',
      label: 'has module',
      key: 'module',
      present: true,
    }
    expect(runCheck(check, withInput({frontmatter: {module: 'greeting'}})).pass).toBe(true)
  })

  it('present: fails when the frontmatter is null', () => {
    const check: TutorialCheck = {
      kind: 'frontmatter-key',
      id: 'a',
      label: 'has module',
      key: 'module',
      present: true,
    }
    expect(runCheck(check, emptyInput()).pass).toBe(false)
  })

  it('present: fails when the key is absent', () => {
    const check: TutorialCheck = {
      kind: 'frontmatter-key',
      id: 'a',
      label: 'has module',
      key: 'module',
      present: true,
    }
    expect(runCheck(check, withInput({frontmatter: {targets: ['typescript']}})).pass).toBe(false)
  })

  it('present: fails when the key is present but empty', () => {
    const check: TutorialCheck = {
      kind: 'frontmatter-key',
      id: 'a',
      label: 'has module',
      key: 'module',
      present: true,
    }
    expect(runCheck(check, withInput({frontmatter: {module: ''}})).pass).toBe(false)
  })

  it('equals: passes and fails correctly', () => {
    const check: TutorialCheck = {
      kind: 'frontmatter-key',
      id: 'a',
      label: 'module is greeting',
      key: 'module',
      equals: 'greeting',
    }
    expect(runCheck(check, withInput({frontmatter: {module: 'greeting'}})).pass).toBe(true)
    expect(runCheck(check, withInput({frontmatter: {module: 'other'}})).pass).toBe(false)
  })

  it('contains: matches array membership and string substring', () => {
    const check: TutorialCheck = {
      kind: 'frontmatter-key',
      id: 'a',
      label: 'deps has tokens',
      key: 'deps',
      contains: 'auth/tokens',
    }
    expect(runCheck(check, withInput({frontmatter: {deps: ['auth/tokens']}})).pass).toBe(true)
    expect(runCheck(check, withInput({frontmatter: {deps: ['other']}})).pass).toBe(false)
    expect(runCheck(check, withInput({frontmatter: {deps: 'auth/tokens and more'}})).pass).toBe(true)
  })
})

describe('objective checker: test-count', () => {
  it('passes when tests meet the minimum', () => {
    const check: TutorialCheck = {kind: 'test-count', id: 'a', label: 'one test', min: 1}
    expect(runCheck(check, withInput({frontmatter: {tests: [{name: 't'}]}})).pass).toBe(true)
  })

  it('fails when there are too few tests', () => {
    const check: TutorialCheck = {kind: 'test-count', id: 'a', label: 'two tests', min: 2}
    expect(runCheck(check, withInput({frontmatter: {tests: [{name: 't'}]}})).pass).toBe(false)
  })

  it('fails when tests is absent', () => {
    const check: TutorialCheck = {kind: 'test-count', id: 'a', label: 'one test', min: 1}
    expect(runCheck(check, withInput({frontmatter: {module: 'x'}})).pass).toBe(false)
  })
})

describe('objective checker: prompt-contains', () => {
  it('passes when the pattern matches the resolved prompt file', () => {
    const check: TutorialCheck = {
      kind: 'prompt-contains',
      id: 'a',
      label: 'mentions trim',
      pattern: 'trim',
    }
    expect(runCheck(check, withInput({files: {'greeting.napl': 'body trims whitespace'}})).pass).toBe(true)
  })

  it('fails when the pattern is absent', () => {
    const check: TutorialCheck = {
      kind: 'prompt-contains',
      id: 'a',
      label: 'mentions trim',
      pattern: 'trim',
    }
    expect(runCheck(check, withInput({files: {'greeting.napl': 'body does nothing'}})).pass).toBe(false)
  })

  it('honours an explicit target file', () => {
    const check: TutorialCheck = {
      kind: 'prompt-contains',
      id: 'a',
      label: 'second module',
      pattern: 'deps',
      target: 'second.napl',
    }
    expect(runCheck(check, withInput({files: {'first.napl': 'nothing', 'second.napl': 'deps: [first]'}})).pass).toBe(
      true,
    )
  })

  it('fails when the target file is missing', () => {
    const check: TutorialCheck = {
      kind: 'prompt-contains',
      id: 'a',
      label: 'missing',
      pattern: 'x',
      target: 'nope.napl',
    }
    expect(runCheck(check, withInput({files: {'a.napl': 'x'}})).pass).toBe(false)
  })

  it('fails safely on an invalid regex', () => {
    const check: TutorialCheck = {
      kind: 'prompt-contains',
      id: 'a',
      label: 'bad regex',
      pattern: '(',
    }
    expect(runCheck(check, withInput({files: {'a.napl': 'anything'}})).pass).toBe(false)
  })

  it('matches the body only, ignoring a pattern that appears solely in the frontmatter', () => {
    const check: TutorialCheck = {
      kind: 'prompt-contains',
      id: 'a',
      label: 'body states the form',
      pattern: 'Hello,',
      target: 'greeting.napl',
    }
    const starter =
      '---\nmodule: greeting\ntests:\n  - expect: { message: "Hello, World!" }\n---\n# Greeting\n\nDescribe what this module should do.\n'
    const solved =
      '---\nmodule: greeting\ntests:\n  - expect: { message: "Hello, World!" }\n---\n# Greeting\n\nReturn a greeting of the form Hello, <name>!\n'
    expect(runCheck(check, withInput({files: {'greeting.napl': starter}})).pass).toBe(false)
    expect(runCheck(check, withInput({files: {'greeting.napl': solved}})).pass).toBe(true)
  })
})

describe('objective checker: generation-ran', () => {
  it('passes when a run completed (any engine)', () => {
    const check: TutorialCheck = {kind: 'generation-ran', id: 'a', label: 'ran'}
    expect(runCheck(check, withInput({lastRun: {engine: 'replay', completed: true}})).pass).toBe(true)
  })

  it('fails when no run happened', () => {
    const check: TutorialCheck = {kind: 'generation-ran', id: 'a', label: 'ran'}
    expect(runCheck(check, emptyInput()).pass).toBe(false)
  })

  it('fails when the run did not complete', () => {
    const check: TutorialCheck = {kind: 'generation-ran', id: 'a', label: 'ran'}
    expect(runCheck(check, withInput({lastRun: {engine: 'live', completed: false}})).pass).toBe(false)
  })

  it('pins the engine when requested', () => {
    const check: TutorialCheck = {
      kind: 'generation-ran',
      id: 'a',
      label: 'ran live',
      engine: 'live',
    }
    expect(runCheck(check, withInput({lastRun: {engine: 'replay', completed: true}})).pass).toBe(false)
    expect(runCheck(check, withInput({lastRun: {engine: 'live', completed: true}})).pass).toBe(true)
  })
})

describe('objective checker: mapl-entry', () => {
  it('passes when a matching kind is present', () => {
    const check: TutorialCheck = {
      kind: 'mapl-entry',
      id: 'a',
      label: 'ambiguity seen',
      maplKind: 'ambiguity',
    }
    expect(runCheck(check, withInput({mapl: [{kind: 'ambiguity'}]})).pass).toBe(true)
  })

  it('fails when no matching kind is present', () => {
    const check: TutorialCheck = {
      kind: 'mapl-entry',
      id: 'a',
      label: 'ambiguity seen',
      maplKind: 'ambiguity',
    }
    expect(runCheck(check, withInput({mapl: [{kind: 'no-op'}]})).pass).toBe(false)
  })
})

describe('objective checker: edited-since-solve', () => {
  it('passes when edited since solve', () => {
    const check: TutorialCheck = {kind: 'edited-since-solve', id: 'a', label: 'edited'}
    expect(runCheck(check, withInput({editedSinceSolve: true})).pass).toBe(true)
  })

  it('fails when not edited since solve', () => {
    const check: TutorialCheck = {kind: 'edited-since-solve', id: 'a', label: 'edited'}
    expect(runCheck(check, withInput({editedSinceSolve: false})).pass).toBe(false)
  })
})

describe('objective checker: aggregation', () => {
  it('runChecks maps every check and allPass reduces', () => {
    const checks: TutorialCheck[] = [
      {kind: 'no-diagnostic', id: 'a', label: 'no errors'},
      {kind: 'frontmatter-key', id: 'b', label: 'module', key: 'module', present: true},
    ]
    const results = runChecks(checks, withInput({frontmatter: {module: 'x'}}))
    expect(results).toHaveLength(2)
    expect(allPass(results)).toBe(true)
    const failing = runChecks(checks, emptyInput())
    expect(allPass(failing)).toBe(false)
  })
})
