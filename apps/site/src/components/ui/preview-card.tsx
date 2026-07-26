import {PreviewCard as PreviewCardPrimitive} from '@base-ui/react/preview-card'

import {cn} from '@/lib/utils'

function PreviewCard({...props}: PreviewCardPrimitive.Root.Props) {
  return <PreviewCardPrimitive.Root data-slot="preview-card" {...props} />
}

function PreviewCardTrigger({...props}: PreviewCardPrimitive.Trigger.Props) {
  return <PreviewCardPrimitive.Trigger data-slot="preview-card-trigger" {...props} />
}

function PreviewCardContent({
  className,
  align = 'start',
  side = 'top',
  sideOffset = 8,
  children,
  ...props
}: PreviewCardPrimitive.Popup.Props & {
  align?: PreviewCardPrimitive.Positioner.Props['align']
  side?: PreviewCardPrimitive.Positioner.Props['side']
  sideOffset?: number
}) {
  return (
    <PreviewCardPrimitive.Portal data-slot="preview-card-portal">
      <PreviewCardPrimitive.Positioner
        data-slot="preview-card-positioner"
        align={align}
        side={side}
        sideOffset={sideOffset}
        className="z-50"
      >
        <PreviewCardPrimitive.Popup
          data-slot="preview-card-content"
          className={cn(
            'w-80 max-w-[calc(100vw-2rem)] origin-[var(--transform-origin)] rounded-lg border border-border bg-popover p-3 text-sm text-popover-foreground shadow-md outline-none transition duration-150 data-ending-style:scale-95 data-ending-style:opacity-0 data-starting-style:scale-95 data-starting-style:opacity-0',
            className,
          )}
          {...props}
        >
          {children}
        </PreviewCardPrimitive.Popup>
      </PreviewCardPrimitive.Positioner>
    </PreviewCardPrimitive.Portal>
  )
}

export {PreviewCard, PreviewCardTrigger, PreviewCardContent}
