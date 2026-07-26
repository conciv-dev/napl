import {describe, expect, it} from 'vitest'
import {
  type DraftEnvelope,
  decodeDraft,
  encodeDraft,
  encodeDraftFragment,
  MAX_COMPRESSED_LENGTH,
  parseDraftFragment,
} from '../src/lib/state-codecs/draft-codec'

const E1_COMPRESSED = 'N4IgbiBcCMA0IBsCmBnFB7AdlEAzATlgC4C2AhkUUviPLgJbIpSjn2YB0mZADgjiXQATAK7JIAAiFJBAHWwBfBUA'
const E2_COMPRESSED =
  'N4IgbiBcCMA0IBsCmBnFB7AdlEmCGAtkgLQCe6ArgE7EHoAmFyI8AZgJbIpSh4B0+AA4IcADxYgARnwzUAxkhykQAX3h45AF3ZgkAMU6LIUmZSoKJVJMLzLIoG6ST0oAbVDOA5kgCSL40jQEnLoBAR4mPR+OHJB8Jp4VN6aAHIMvv64QWoe9N7RAQBMwaHhkQUgcsXxiclp9Bk4mNUgGtpYFXjFKgC6KipAA'
const UNSUPPORTED_COMPRESSED = 'N4IgbiBcBMA0IBsCmBnFB7AdlEAzATlgC4C2AhkUUviPLgJbIpSjn2YB0mZADgjgA8QAX2FA'
const PROTO_COMPRESSED = 'N4IgbiBcCMA0IBsCmBnFB7AdlEAzATlgC4C2AhkUUviPLgJbIpSjn2YB0mZADgjugDWtEAH1RPQkXTicADxABfRUA'
const CTOR_COMPRESSED =
  'N4IgbiBcCMA0IBsCmBnFB7AdlEAzATlgC4C2AhkUUviPLgJbIpSjn2YB0mZADgjugDWtEAGMsKIvgCuoouhqQQADxABfNUA'
const OVERSIZE_DECOMPRESSED_COMPRESSED =
  'N4IgbiBcCMA0IBsCmBnFB7AdlEAzATlgC4C2AhkUUviPLgJbIpSjn2YB0mZADgjgEEhwkaLHiJkqdJmy58hYqXKVqteo2at2nbr36Dho8ZOmz5i5avWbtu-YeOnzl67fuPnr95++--gMCg4JDQsPCIyKjomNi4+ITEpOSU1LT0jMys7JzcvPyCwqLiktKy8orKquqa2rr6hsam5pbWtvaOzq7unt6+-oHBoeGR0bHxicmp6ZnZufmFxaXlldW19Y3Nre2d3b39g8Oj45PTs-OLy6vrm9u7+4fHp+eX17f3j8+v75-fv-+AYCgcCQaCweCIZCodCYbC4fCEYikciUai0eiMZisdicbi8fiCYSicSSaSyeSKZSqdSabS6fSGYymcyWay2eyOZyudyeby+fyBYKhcKRaKxeKJZKpdKZbK5fKFYqlcqVaq1eqNZqtdqdbq9fqDYajcaTaazeaLZardabba7faHY6nc6Xa63e6PZ6vd6fb6-f6A4Gg8GQ6Gw+GI5Go9GY7G4-GE4mk8mU6m0+mM5ms9mc7m8-mC4Wi8WS6Wy+WK5Wq9Wa7W6-WG42m82W622+2O52u92e72+-2B4Oh8OR6Ox+OJ5Op9OZ7O5-OF4ul8uV6u1+uN5ut9ud7u9-uD4ej8eT6ez+eL5er9eb7e7-eH4+n8+X6+3++P5+v9+f7+--+AMAoDgJA0CwPAiDIKg6CYNguD4IQxCkOQlDULQ9CMMwrDsJw3C8PwgjCKI4iSNIsjyIoyiqOomjaLo+iGMYpjmJY1i2PYjjOK47ieN4vj+IEwShOEkTRLE8SJMkqTpJk2S5PkhTFKU5SVNUtT1I0zStO0nTdL0-SDMMozjJM0yzPMizLKs6ybNsuz7IcxynOclzXLc9yPM8rzvJ83y-P8gLAqC4KQtCsLwoiyKouimLYri+KEsSpLkpS1K0vSjLMqy7KctyvL8oKwqiuKkrSrK8qKsqqrqpq2q6vqhrGqa5qWtatr2o6zquu6nrer6-qBsGobhpG0axvGibJqm6aZtmub5oWxaluWlbVrW9aNs2rbtp23a9v2g7DqO46TtOs7zouy6ruum7bru+6Hsep7npe163vej7Pq+76ft+v7-oBwGgeBkHQbB8GIchqHoZh2G4fhhHEaR5GUdRtH0YxzGsexnHcbx-GCcJoniZJ0myfJinKap6madpun6YZxmmeZlnWbZ9mOc5rnuZ53m+f5gXBaF4WRdFsXohAABfSWgA'
const NOT_ALLOWED_COMPRESSED = 'N4IgbiBcCMA0IBsCmBnFB7AdlEAzATlgC4C2AhkUUviPLgJbIpShJiMB0mZADgjgA8QAX2FA'

const e1: DraftEnvelope = {v: 1, lesson: 'frontmatter', files: {'main.napl': 'module: demo\n'}}
const e2: DraftEnvelope = {
  v: 1,
  lesson: 'name-your-module',
  files: {'a.napl': 'x', 'b.source': 'y'},
  activeFile: 'b.source',
  replay: {
    played: [
      {edgeId: 'e1', commandId: 'c1', targetNodeId: 'n1'},
      {edgeId: 'e2', commandId: 'c2', targetNodeId: 'n2', actionId: 'a2'},
    ],
  },
}

describe('draft envelope encode', () => {
  it('compresses the simple envelope to the pinned string', () => {
    expect(encodeDraft(e1)).toBe(E1_COMPRESSED)
  })

  it('compresses the envelope with active file and replay to the pinned string', () => {
    expect(encodeDraft(e2)).toBe(E2_COMPRESSED)
  })

  it('round-trips the simple envelope through decode', () => {
    const decoded = decodeDraft(encodeDraft(e1), {lesson: 'frontmatter'})
    expect(decoded).not.toBeNull()
    expect(decoded?.v).toBe(1)
    expect(decoded?.lesson).toBe('frontmatter')
    expect({...decoded?.files}).toEqual({'main.napl': 'module: demo\n'})
  })

  it('produces "draft/" prefixed fragment output', () => {
    expect(encodeDraftFragment(e1)).toBe(`draft/${E1_COMPRESSED}`)
  })
})

describe('draft envelope decode', () => {
  it('decodes the pinned simple envelope', () => {
    const decoded = decodeDraft(E1_COMPRESSED, {lesson: 'frontmatter'})
    expect(decoded).not.toBeNull()
    expect(decoded?.lesson).toBe('frontmatter')
    expect({...decoded?.files}).toEqual({'main.napl': 'module: demo\n'})
    expect(decoded?.activeFile).toBeUndefined()
    expect(decoded?.replay).toBeUndefined()
  })

  it('decodes the pinned replay envelope with active file and played log', () => {
    const decoded = decodeDraft(E2_COMPRESSED, {lesson: 'name-your-module'})
    expect(decoded).not.toBeNull()
    expect(decoded?.lesson).toBe('name-your-module')
    expect({...decoded?.files}).toEqual({'a.napl': 'x', 'b.source': 'y'})
    expect(decoded?.activeFile).toBe('b.source')
    expect(decoded?.replay).toEqual({
      played: [
        {edgeId: 'e1', commandId: 'c1', targetNodeId: 'n1'},
        {edgeId: 'e2', commandId: 'c2', targetNodeId: 'n2', actionId: 'a2'},
      ],
    })
  })

  it('rejects an unsupported envelope version', () => {
    expect(decodeDraft(UNSUPPORTED_COMPRESSED, {lesson: 'frontmatter'})).toBeNull()
  })

  it('rejects malformed compressed input', () => {
    expect(decodeDraft('this-is-not-a-valid-lz-payload', {lesson: 'frontmatter'})).toBeNull()
  })

  it('rejects the empty compressed string', () => {
    expect(decodeDraft('', {lesson: 'frontmatter'})).toBeNull()
  })

  it('rejects oversize compressed input before decompression', () => {
    const oversize = 'A'.repeat(MAX_COMPRESSED_LENGTH + 1)
    expect(oversize.length).toBe(8193)
    expect(decodeDraft(oversize, {lesson: 'frontmatter'})).toBeNull()
  })

  it('rejects an oversize decompressed payload after passing the input allocation guard', () => {
    expect(OVERSIZE_DECOMPRESSED_COMPRESSED.length).toBeLessThanOrEqual(MAX_COMPRESSED_LENGTH)
    expect(decodeDraft(OVERSIZE_DECOMPRESSED_COMPRESSED, {lesson: 'frontmatter'})).toBeNull()
  })

  it('rejects a fragment whose lesson does not match the route', () => {
    expect(decodeDraft(E1_COMPRESSED, {lesson: 'name-your-module'})).toBeNull()
  })

  it('rejects a file name absent from the allowed list', () => {
    expect(decodeDraft(NOT_ALLOWED_COMPRESSED, {lesson: 'frontmatter', files: ['main.napl']})).toBeNull()
  })

  it('rejects a forbidden prototype file key', () => {
    expect(decodeDraft(CTOR_COMPRESSED, {lesson: 'frontmatter'})).toBeNull()
  })

  it('drops a __proto__ file key without polluting Object.prototype', () => {
    const decoded = decodeDraft(PROTO_COMPRESSED, {lesson: 'frontmatter'})
    expect(decoded).not.toBeNull()
    const files = decoded?.files ?? {}
    expect(Object.prototype.hasOwnProperty.call(files, '__proto__')).toBe(false)
    expect({...files}).toEqual({'main.napl': 'ok'})
    const probe: Record<string, unknown> = {}
    expect(probe.polluted).toBeUndefined()
  })
})

describe('draft fragment parse', () => {
  it('parses a draft fragment with a leading hash', () => {
    const decoded = parseDraftFragment(`#draft/${E1_COMPRESSED}`, {lesson: 'frontmatter'})
    expect(decoded?.lesson).toBe('frontmatter')
  })

  it('parses a draft fragment without a leading hash', () => {
    const decoded = parseDraftFragment(`draft/${E1_COMPRESSED}`, {lesson: 'frontmatter'})
    expect(decoded?.lesson).toBe('frontmatter')
  })

  it('rejects a fragment without the draft prefix', () => {
    expect(parseDraftFragment(`#other/${E1_COMPRESSED}`, {lesson: 'frontmatter'})).toBeNull()
  })
})
