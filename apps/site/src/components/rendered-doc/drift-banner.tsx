import type {ReactElement} from 'react'
import {TriangleAlert} from 'lucide-react'
import type {DriftReport} from '@/lib/rendered-doc/layer-inputs'

export function DriftBanner({drift}: {drift: DriftReport}): ReactElement {
  const heading = drift.side === 'code' ? 'Output has drifted' : 'Prompt has drifted'
  return (
    <div
      role="status"
      className="flex items-start gap-2.5 rounded-lg border border-amber-500/40 bg-amber-500/10 px-4 py-3 text-sm text-amber-900 dark:text-amber-200"
    >
      <TriangleAlert className="mt-0.5 size-4 shrink-0 text-amber-600 dark:text-amber-400" aria-hidden />
      <div>
        <span className="font-medium">{heading}. </span>
        <span>{drift.banner}</span>
      </div>
    </div>
  )
}
