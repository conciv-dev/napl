import defaultMdxComponents from 'fumadocs-ui/mdx'
import * as TabsComponents from 'fumadocs-ui/components/tabs'
import * as FilesComponents from 'fumadocs-ui/components/files'
import {Step, Steps} from 'fumadocs-ui/components/steps'
import {TypeTable} from 'fumadocs-ui/components/type-table'
import {Accordion, Accordions} from 'fumadocs-ui/components/accordion'
import {CalloutContainer, CalloutTitle, CalloutDescription} from 'fumadocs-ui/components/callout'
import {Mermaid} from './mermaid'
import {NaplPlayground} from './playground/napl-playground'
import {NaplExample} from './napl-example/napl-example'
import {ReferenceHover, HoverBlock} from './reference/reference-hover'
import {ReferenceGuarantees} from './reference/reference-guarantees'
import type {MDXComponents} from 'mdx/types'
import type {ComponentProps, ReactElement} from 'react'

const DefaultAnchor = defaultMdxComponents.a ?? 'a'

function MdxAnchor(props: ComponentProps<'a'>): ReactElement {
  if ((props.href ?? '').startsWith('#')) {
    return <a {...props} />
  }
  return <DefaultAnchor {...props} />
}

function getMDXComponents(components?: MDXComponents) {
  return {
    ...defaultMdxComponents,
    a: MdxAnchor,
    ...TabsComponents,
    ...FilesComponents,
    Step,
    Steps,
    TypeTable,
    Accordion,
    Accordions,
    Mermaid,
    NaplPlayground,
    NaplExample,
    CalloutContainer,
    CalloutTitle,
    CalloutDescription,
    ReferenceHover,
    HoverBlock,
    ReferenceGuarantees,
    ...components,
  } satisfies MDXComponents
}

export const useMDXComponents = getMDXComponents

declare global {
  type MDXProvidedComponents = ReturnType<typeof getMDXComponents>
}
