import type {ReactElement} from 'react'
import {Heading} from 'fumadocs-ui/components/heading'
import type {ReferenceSection as ReferenceSectionData} from '@/lib/reference'
import {ReferencePayload} from './reference-payload'
import {ReferenceGuarantees} from './reference-guarantees'
import {ReferenceSourceHover} from './reference-source-hover'

const slugify = (text: string): string =>
  text
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')

export interface ReferenceSectionProps {
  section: ReferenceSectionData
}

export function ReferenceSection({section}: ReferenceSectionProps): ReactElement | null {
  if (section.docs.length === 0) return null
  const heading = section.heading
  const anchor = heading ? slugify(heading.text) : undefined
  const headingTag = heading?.level === 3 ? 'h3' : 'h2'

  return (
    <section aria-labelledby={anchor}>
      {heading ? (
        <Heading as={headingTag} id={anchor}>
          {heading.text}
        </Heading>
      ) : null}
      <ReferenceSourceHover files={section.files} />
      {section.docs.map((payload) => (
        <ReferencePayload key={`${payload.directive}-${payload.lines[0]}`} payload={payload} />
      ))}
      <ReferenceGuarantees caseNames={section.caseNames} />
    </section>
  )
}
