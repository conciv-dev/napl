import type {ReactElement} from 'react'
import {Check} from 'lucide-react'
import defaultMdxComponents from 'fumadocs-ui/mdx'

const Table = defaultMdxComponents.table

export interface ReferenceGuarantee {
  name: string
  id: string
}

export interface ReferenceGuaranteesProps {
  guarantees: ReferenceGuarantee[]
}

export function ReferenceGuarantees({guarantees}: ReferenceGuaranteesProps): ReactElement | null {
  if (guarantees.length === 0) return null
  return (
    <>
      <p className="text-sm font-medium text-[var(--fd-muted-foreground)]">
        Pinned guarantees for this section ({guarantees.length})
      </p>
      <Table>
        <thead>
          <tr>
            <th>Guarantee</th>
            <th className="w-16 text-center">Status</th>
          </tr>
        </thead>
        <tbody>
          {guarantees.map((guarantee) => (
            <tr key={guarantee.id} id={guarantee.id} className="scroll-m-28">
              <td>{guarantee.name}</td>
              <td className="text-center">
                <Check aria-hidden="true" className="inline-block size-4 text-[var(--fd-primary)]" />
                <span className="sr-only">Pinned</span>
              </td>
            </tr>
          ))}
        </tbody>
      </Table>
    </>
  )
}
