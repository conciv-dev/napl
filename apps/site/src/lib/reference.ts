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
  preview: string | null
}

export interface ReferenceToc {
  title: string
  url: string
  depth: number
}

export interface ReferenceGuarantee {
  name: string
  id: string
}

export interface ReferenceSection {
  heading: {text: string; level: number; id: string} | null
  lines: [number, number]
  docs: ReferenceDocsPayload[]
  guarantees: ReferenceGuarantee[]
  files: ReferenceFileRef[]
}

export interface ReferenceModule {
  name: string
  title: string
  description: string | null
  preambleBody: string | null
  promptPath: string
  preambleLines: [number, number] | null
  deps: string[]
  toc: ReferenceToc[]
  sections: ReferenceSection[]
}

export interface ReferenceFixture {
  gitSha: string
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

export function referenceGitSha(): string {
  return fixture.gitSha
}
