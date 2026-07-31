import type {ReactElement} from 'react'
import {Heading} from 'fumadocs-ui/components/heading'
import type {ReferenceDocsPayload, ReferenceSection as ReferenceSectionData} from '@/lib/reference'
import {ReferencePayload} from './reference-payload'
import {ReferenceExampleGroup} from './reference-example-group'
import {ReferenceGuarantees} from './reference-guarantees'
import {ReferenceSourceHover} from './reference-source-hover'

type DocsRun = {kind: 'examples'; items: ReferenceDocsPayload[]} | {kind: 'single'; item: ReferenceDocsPayload}

function groupDocs(docs: ReferenceDocsPayload[]): DocsRun[] {
  const runs: DocsRun[] = []
  for (const doc of docs) {
    if (doc.directive === 'example') {
      const last = runs.at(-1)
      if (last?.kind === 'examples') {
        last.items.push(doc)
        continue
      }
      runs.push({kind: 'examples', items: [doc]})
      continue
    }
    runs.push({kind: 'single', item: doc})
  }
  return runs
}

export interface ReferenceSectionProps {
  section: ReferenceSectionData
}

export function ReferenceSection({section}: ReferenceSectionProps): ReactElement | null {
  if (section.docs.length === 0) return null
  const heading = section.heading
  const headingTag = heading?.level === 3 ? 'h3' : 'h2'

  return (
    <section aria-labelledby={heading?.id}>
      {heading ? (
        <Heading as={headingTag} id={heading.id}>
          {heading.text}
        </Heading>
      ) : null}
      <ReferenceSourceHover files={section.files} />
      {groupDocs(section.docs).map((run, index) =>
        run.kind === 'examples' ? (
          <ReferenceExampleGroup key={`examples-${String(index)}`} examples={run.items} />
        ) : (
          <ReferencePayload key={`${run.item.directive}-${run.item.lines[0]}`} payload={run.item} />
        ),
      )}
      <ReferenceGuarantees guarantees={section.guarantees} />
    </section>
  )
}
