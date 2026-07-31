import type {ReactElement} from 'react'
import {Tab, Tabs} from 'fumadocs-ui/components/tabs'
import type {ReferenceDocsPayload} from '@/lib/reference'
import {ReferenceExample} from './reference-example'

export interface ReferenceExampleGroupProps {
  examples: ReferenceDocsPayload[]
}

function variantRuns(examples: ReferenceDocsPayload[]): ReferenceDocsPayload[][] {
  const runs: ReferenceDocsPayload[][] = []
  for (const example of examples) {
    const name = example.attrs.name
    const last = runs.at(-1)
    const lastName = last?.[0]?.attrs.name
    if (last && name !== undefined && name === lastName) {
      last.push(example)
      continue
    }
    runs.push([example])
  }
  return runs
}

function VariantTabs({variants}: {variants: ReferenceDocsPayload[]}): ReactElement {
  const items = variants.map((_, index) => `Variant ${index + 1}`)
  return (
    <>
      <Tabs items={items} className="my-4 print:hidden">
        {variants.map((variant, index) => (
          <Tab key={`${variant.attrs.name ?? 'variant'}-${index}`} value={items[index]}>
            <ReferenceExample body={variant.body} />
          </Tab>
        ))}
      </Tabs>
      <div className="hidden print:my-4 print:block">
        {variants.map((variant, index) => (
          <ReferenceExample
            key={`print-${variant.attrs.name ?? 'variant'}-${String(index)}`}
            body={variant.body}
            name={items[index]}
          />
        ))}
      </div>
    </>
  )
}

export function ReferenceExampleGroup({examples}: ReferenceExampleGroupProps): ReactElement {
  const runs = variantRuns(examples)
  return (
    <>
      {runs.map((run, index) =>
        run.length > 1 ? (
          <VariantTabs key={`variants-${String(index)}`} variants={run} />
        ) : (
          <ReferenceExample
            key={`${run[0]?.attrs.name ?? 'example'}-${String(run[0]?.lines[0])}`}
            body={run[0]?.body ?? ''}
            name={run[0]?.attrs.name}
          />
        ),
      )}
    </>
  )
}
