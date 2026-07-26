import type {ReactElement} from 'react'
import {ToggleGroup, ToggleGroupItem} from '@/components/ui/toggle-group'
import type {LayerKey, LayerVisibility} from '@/lib/rendered-doc/layer-inputs'

const LAYER_LABEL: Record<LayerKey, string> = {
  attribution: 'Attribution',
  mapl: 'Machine notes',
  directives: 'Directives',
  drift: 'Drift',
}

export interface LayerTogglesProps {
  available: LayerKey[]
  visibility: LayerVisibility
  onChange: (next: LayerVisibility) => void
}

export function LayerToggles({available, visibility, onChange}: LayerTogglesProps): ReactElement | null {
  if (available.length === 0) return null
  const value = available.filter((key) => visibility[key])
  return (
    <ToggleGroup
      multiple
      aria-label="Document layers"
      value={value}
      onValueChange={(next) => {
        const updated: Record<LayerKey, boolean> = {...visibility}
        for (const key of available) {
          updated[key] = next.includes(key)
        }
        onChange(updated)
      }}
      spacing={1}
      className="rounded-lg border border-fd-border bg-fd-card p-0.5"
    >
      {available.map((key) => (
        <ToggleGroupItem
          key={key}
          value={key}
          size="sm"
          className="h-auto rounded-md px-2.5 py-1 text-xs font-normal text-fd-muted-foreground aria-pressed:bg-fd-primary/10 aria-pressed:font-medium aria-pressed:text-fd-primary"
        >
          {LAYER_LABEL[key]}
        </ToggleGroupItem>
      ))}
    </ToggleGroup>
  )
}
