import type {ReactElement} from 'react'
import type {Frontmatter} from '@/lib/rendered-doc/ast-types'
import {Accordion, AccordionContent, AccordionItem, AccordionTrigger} from '@/components/ui/accordion'

function Row({label, value}: {label: string; value: string}): ReactElement {
  return (
    <>
      <dt className="text-fd-muted-foreground">{label}</dt>
      <dd className="font-mono text-fd-foreground">{value}</dd>
    </>
  )
}

export function FrontmatterSummary({frontmatter}: {frontmatter: Frontmatter}): ReactElement {
  const targets = frontmatter.targets.length > 0 ? frontmatter.targets.join(', ') : 'none'
  const deps = frontmatter.deps.length > 0 ? frontmatter.deps.join(', ') : 'none'
  return (
    <Accordion defaultValue={[]} className="rounded-lg border border-fd-border">
      <AccordionItem value="frontmatter" className="border-b-0">
        <AccordionTrigger className="px-4">
          <span className="flex flex-wrap items-baseline gap-x-2">
            <span className="font-mono text-sm text-fd-foreground">{frontmatter.module}</span>
            <span className="text-xs text-fd-muted-foreground">targets {targets}</span>
          </span>
        </AccordionTrigger>
        <AccordionContent className="px-4">
          <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1.5 text-sm">
            <Row label="module" value={frontmatter.module} />
            <Row label="targets" value={targets} />
            <Row label="deps" value={deps} />
          </dl>
        </AccordionContent>
      </AccordionItem>
    </Accordion>
  )
}
