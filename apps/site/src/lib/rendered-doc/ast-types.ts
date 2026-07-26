export interface DocRange {
  byte_start: number
  byte_end: number
  line_start: number
  line_end: number
}

export interface TextSpan extends DocRange {
  kind: 'text'
  text: string
}

export interface InlineCodeSpan extends DocRange {
  kind: 'inline_code'
  text: string
}

export interface EmphasisSpan extends DocRange {
  kind: 'emphasis'
  spans: Span[]
}

export interface StrongSpan extends DocRange {
  kind: 'strong'
  spans: Span[]
}

export type Span = TextSpan | InlineCodeSpan | EmphasisSpan | StrongSpan

export interface SentenceRange extends DocRange {
  spans: Span[]
}

export interface HeadingBlock extends DocRange {
  kind: 'heading'
  level: number
  spans: Span[]
}

export interface ParagraphBlock extends DocRange {
  kind: 'paragraph'
  spans: Span[]
  sentences: SentenceRange[]
}

export interface ListItem extends DocRange {
  spans: Span[]
  sentences: SentenceRange[]
}

export interface ListBlock extends DocRange {
  kind: 'list'
  ordered: boolean
  tight: boolean
  depth: number
  items: ListItem[]
}

export interface CodeFenceBlock extends DocRange {
  kind: 'code_fence'
  info: string
  text: string
}

export interface ThematicBreakBlock extends DocRange {
  kind: 'thematic_break'
}

export interface DirectiveBlock extends DocRange {
  kind: 'directive'
  name: string
  text: string
}

export type Block = HeadingBlock | ParagraphBlock | ListBlock | CodeFenceBlock | ThematicBreakBlock | DirectiveBlock

export interface Frontmatter extends DocRange {
  module: string
  targets: string[]
  deps: string[]
}

export interface Problem {
  message: string
  line: number
}

export interface NaplDocument {
  astVersion: number
  frontmatter: Frontmatter | null
  problems: Problem[]
  body: Block[]
}
