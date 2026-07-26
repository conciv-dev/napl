import {describe, expect, it} from 'vitest'
import {validateReplayFixtures} from '../helpers/validate-replay-fixtures.ts'
import {checkRegistry} from '../helpers/check-registry.ts'

describe('replay and registry validators', () => {
  it('validate-replay-fixtures reports every committed fixture deterministic', async () => {
    const report = await validateReplayFixtures()
    expect(report.ok, `${report.summary}\n${report.failures.join('\n')}`).toBe(true)
  })

  it('check-registry-append-only holds', () => {
    const report = checkRegistry()
    expect(report.ok, `${report.summary}\n${report.errors.join('\n')}`).toBe(true)
  })
})
