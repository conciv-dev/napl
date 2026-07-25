import {Separator} from 'react-resizable-panels'
import type {ReactElement} from 'react'
import {RESIZE_HANDLE} from './playground-classes'

export function NaplResizeHandle(): ReactElement {
  return <Separator className={RESIZE_HANDLE} aria-label="Resize prompt and generated source" />
}
