import referenceData from '@/fixtures/reference.json'

export interface ReferenceDocsPayload {
  directive: string
  attrs: Record<string, string>
  lines: [number, number]
  body: string
}

export interface ReferenceFileRef {
  path: string
  claim: 'whole' | 'range'
  lines: [number, number] | null
  text: string | null
}

export interface ReferenceSection {
  heading: {text: string; level: number} | null
  lines: [number, number]
  docs: ReferenceDocsPayload[]
  caseNames: string[]
  files: ReferenceFileRef[]
}

export interface ReferenceModule {
  name: string
  title: string
  description: string | null
  preambleBody: string | null
  deps: string[]
  sections: ReferenceSection[]
}

export interface ReferenceFixture {
  order: string[]
  modules: ReferenceModule[]
}

const fixture = referenceData as ReferenceFixture

export function referenceModules(): ReferenceModule[] {
  return fixture.modules
}

export function referenceOrder(): string[] {
  return fixture.order
}

export function referenceModule(name: string): ReferenceModule | null {
  return fixture.modules.find((module) => module.name === name) ?? null
}
