import init, {
  attribution_at_file_line,
  attribution_at_prompt_line,
  body_line_to_doc_line,
  doc_line_to_body_line,
  parse_frontmatter_diagnostics,
} from '@napl-lang/wasm/pkg'
import wasmUrl from '../../../../packages/napl-wasm/pkg/napl_wasm_bg.wasm?url'
import type {AttributionSpan, Diagnostic} from '@napl-lang/wasm'

let ready: Promise<void> | null = null

export function ensureNaplWasm(): Promise<void> {
  if (!ready) {
    ready = init({module_or_path: wasmUrl})
      .then(() => undefined)
      .catch((error: unknown) => {
        ready = null
        throw error
      })
  }
  return ready
}

export function parseFrontmatterDiagnostics(content: string): Diagnostic[] {
  return JSON.parse(parse_frontmatter_diagnostics(content)) as Diagnostic[]
}

export function attributionAtPromptLine(attribution: string, promptLine: number): AttributionSpan[] {
  return JSON.parse(attribution_at_prompt_line(attribution, promptLine)) as AttributionSpan[]
}

export function attributionAtFileLine(attribution: string, file: string, line: number): AttributionSpan[] {
  return JSON.parse(attribution_at_file_line(attribution, file, line)) as AttributionSpan[]
}

export function docLineToBodyLine(content: string, docLine: number): number | null {
  return JSON.parse(doc_line_to_body_line(content, docLine)) as number | null
}

export function bodyLineToDocLine(content: string, bodyLine: number): number | null {
  return JSON.parse(body_line_to_doc_line(content, bodyLine)) as number | null
}

export type {AttributionSpan, Diagnostic}
