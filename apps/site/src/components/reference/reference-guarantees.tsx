import type {ReactElement} from 'react'
import type {ReferenceGuarantee} from '@/lib/reference'

export interface ReferenceGuaranteesProps {
  guarantees: ReferenceGuarantee[]
}

export function ReferenceGuarantees({guarantees}: ReferenceGuaranteesProps): ReactElement | null {
  if (guarantees.length === 0) return null
  return (
    <div className="my-4">
      <p className="mb-2 text-sm font-medium text-[var(--fd-foreground)]">
        Pinned guarantees for this section ({guarantees.length})
      </p>
      <ul className="flex flex-col gap-1.5">
        {guarantees.map((guarantee) => (
          <li
            key={guarantee.id}
            id={guarantee.id}
            className="scroll-m-28 rounded-[8px] border border-[var(--fd-border)] px-3 py-2 text-sm text-[var(--fd-muted-foreground)]"
          >
            {guarantee.name}
          </li>
        ))}
      </ul>
    </div>
  )
}
