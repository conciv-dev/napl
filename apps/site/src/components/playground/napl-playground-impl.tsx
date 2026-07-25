import {
  createReplayEngine,
  languageForFilename,
  NaplEditor,
  type EditorDiagnostic,
  type EditorLanguage,
  type HighlightRange,
  type HoverCard,
  type HoverContext,
  type PlaygroundFile,
  type ReplayEngine,
  type ReplaySnapshot,
} from '@napl-lang/editor'
import '@napl-lang/editor/styles.css'
import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactElement,
  type ReactNode,
} from 'react'
import {ensureNaplWasm, parseFrontmatterDiagnostics} from '@/lib/napl-wasm.browser'
import {excerptFromContent, promptHighlightsFor, resolveGeneratedHover, resolvePromptHover} from '@/lib/attribution'
import type {ShowcaseModule} from '@/lib/fixtures'
import {Group, Panel} from 'react-resizable-panels'
import {ReplayMargin} from './replay-margin'
import {NaplMotionProvider} from './napl-motion-provider'
import {NaplResizeHandle} from './napl-resize-handle'
import {NaplFileTabs, type NaplTab} from './napl-file-tabs'
import {
  GEN_BUTTON,
  GHOST_BUTTON,
  GROUP,
  PANE,
  PANE_DIVIDER,
  PANE_IN_GROUP,
  PANEL,
  PANES,
  PANES_HOST,
  SCRUB,
  STATUS,
  TOOLBAR,
} from './playground-classes'

const editorLanguageForFile = (file: PlaygroundFile): EditorLanguage => {
  if (file.language === 'napl') return 'napl'
  if (file.language === 'mapl') return 'mapl'
  return languageForFilename(file.name)
}

const PANES_BREAKPOINT = 720

function PlaygroundPanes({langPane, genPane}: {langPane: ReactNode; genPane: ReactNode | null}): ReactElement {
  const hostRef = useRef<HTMLDivElement | null>(null)
  const [wide, setWide] = useState(true)

  useLayoutEffect(() => {
    const host = hostRef.current
    if (!host) return undefined
    const measure = () => setWide(host.getBoundingClientRect().width >= PANES_BREAKPOINT)
    measure()
    if (typeof ResizeObserver === 'undefined') return undefined
    const observer = new ResizeObserver(measure)
    observer.observe(host)
    return () => observer.disconnect()
  }, [])

  let content: ReactNode
  if (!genPane) {
    content = (
      <div className={PANE} data-pane="language">
        {langPane}
      </div>
    )
  } else if (!wide) {
    content = (
      <div className={PANES}>
        <div className={PANE} data-pane="language">
          {langPane}
        </div>
        <div className={`${PANE} ${PANE_DIVIDER}`} data-pane="generated">
          {genPane}
        </div>
      </div>
    )
  } else {
    content = (
      <Group orientation="horizontal" className={GROUP}>
        <Panel defaultSize="50%" minSize="30%" className={PANEL}>
          <div className={`${PANE} ${PANE_IN_GROUP}`} data-pane="language">
            {langPane}
          </div>
        </Panel>
        <NaplResizeHandle />
        <Panel defaultSize="50%" minSize="30%" className={PANEL}>
          <div className={`${PANE} ${PANE_IN_GROUP}`} data-pane="generated">
            {genPane}
          </div>
        </Panel>
      </Group>
    )
  }

  return (
    <div className={PANES_HOST} ref={hostRef}>
      {content}
    </div>
  )
}

export interface NaplPlaygroundClientProps {
  module: ShowcaseModule
  compact?: boolean
  speed?: number
  showGen?: boolean
  readOnly?: boolean
  onReady?: () => void
}

export function NaplPlaygroundClient({
  module,
  compact = false,
  speed = 1,
  showGen = true,
  readOnly = false,
  onReady,
}: NaplPlaygroundClientProps): ReactElement {
  const langEditorId = useId()
  const genEditorId = useId()
  const [wasmReady, setWasmReady] = useState(false)
  const [prompt, setPrompt] = useState(module.prompt.content)
  const [snapshot, setSnapshot] = useState<ReplaySnapshot | null>(null)
  const [activeLangFile, setActiveLangFile] = useState(module.prompt.file)
  const [activeGenFile, setActiveGenFile] = useState(module.files[0]?.path ?? '')
  const [promptHighlight, setPromptHighlight] = useState<HighlightRange[]>([])
  const [genHighlight, setGenHighlight] = useState<Record<string, HighlightRange[]>>({})
  const activeGenFileRef = useRef(activeGenFile)
  activeGenFileRef.current = activeGenFile
  const promptRef = useRef(prompt)
  promptRef.current = prompt

  const engineRef = useRef<ReplayEngine | null>(null)
  if (!engineRef.current) {
    engineRef.current = createReplayEngine(module.session, {speed})
  }
  const engine = engineRef.current

  useEffect(() => {
    let active = true
    ensureNaplWasm().then(() => {
      if (active) setWasmReady(true)
    })
    return () => {
      active = false
    }
  }, [])

  useEffect(() => engine.subscribe(setSnapshot), [engine])

  const onReadyRef = useRef(onReady)
  onReadyRef.current = onReady
  useEffect(() => {
    const raf = requestAnimationFrame(() => onReadyRef.current?.())
    return () => cancelAnimationFrame(raf)
  }, [])

  const state = snapshot?.state ?? null
  const running = snapshot?.playing ?? false
  const started = (snapshot?.position ?? 0) > 0

  const diagnostics = useCallback(
    (content: string): EditorDiagnostic[] => {
      if (!wasmReady) return []
      return parseFrontmatterDiagnostics(content).map((diagnostic) => ({
        line: diagnostic.line,
        severity: diagnostic.severity,
        message: diagnostic.message,
      }))
    },
    [wasmReady],
  )

  const promptDiagnostics = useMemo(() => (wasmReady ? parseFrontmatterDiagnostics(prompt) : []), [wasmReady, prompt])

  const promptHover = useCallback(
    (context: HoverContext): HoverCard | null => {
      if (!wasmReady || !module.attributionYaml) return null
      const spans = resolvePromptHover(context.content, module.attributionYaml, module.promptAtGen, context.line)
      const chosen = spans[0]
      if (!chosen) return null
      setPromptHighlight(promptHighlightsFor(spans))
      const grouped: Record<string, HighlightRange[]> = {}
      for (const span of spans) {
        ;(grouped[span.file] ??= []).push(span.lines)
      }
      setGenHighlight(grouped)
      const excerptFile = module.files.find((file) => file.path === chosen.file)
      return {
        kind: 'card',
        excerpt: excerptFile
          ? {
              code: excerptFromContent(excerptFile.content, chosen.lines),
              caption: chosen.note,
              language: languageForFilename(chosen.file),
            }
          : undefined,
        meta: `${chosen.file} · lines ${chosen.lines[0]}–${chosen.lines[1]}`,
        jump: {label: `Go to ${chosen.file}:${chosen.lines[0]} ↵`, onJump: () => setActiveGenFile(chosen.file)},
      }
    },
    [wasmReady, module.attributionYaml, module.promptAtGen, module.files],
  )

  const generatedHover = useCallback(
    (context: HoverContext): HoverCard | null => {
      if (!wasmReady || !module.attributionYaml) return null
      const active = activeGenFileRef.current
      const spans = resolveGeneratedHover(
        promptRef.current,
        module.attributionYaml,
        module.promptAtGen,
        active,
        context.line,
      )
      const chosen = spans[0]
      if (!chosen) return null
      setPromptHighlight([chosen.promptDocLines])
      setGenHighlight({[active]: [chosen.lines]})
      return {
        kind: 'card',
        heading: 'Comes from the prompt',
        quote: chosen.sentence || undefined,
        meta: `${module.prompt.file} · lines ${chosen.promptLines[0]}–${chosen.promptLines[1]} · ${chosen.note}`,
        jump: {
          label: `Go to ${module.prompt.file}:${chosen.promptDocLines[0]} ↵`,
          onJump: () => setActiveLangFile(module.prompt.file),
        },
      }
    },
    [wasmReady, module.attributionYaml, module.prompt.file, module.promptAtGen],
  )

  const editedPaths = useMemo(
    () => new Set(module.session.events.filter((event) => event.type === 'file-edit').map((event) => event.path)),
    [module.session],
  )

  const replaying = snapshot ? snapshot.playing || (snapshot.position > 0 && !snapshot.done) : false

  const genFiles = useMemo<PlaygroundFile[]>(
    () =>
      module.files.map((file) => ({
        name: file.path,
        language: 'source' as const,
        content: editedPaths.has(file.path) && replaying ? (state?.files[file.path] ?? '') : file.content,
        readOnly: true,
      })),
    [module.files, state, editedPaths, replaying],
  )

  const langFiles = useMemo<PlaygroundFile[]>(() => {
    const machine: PlaygroundFile[] =
      module.maplContent.trim().length > 0
        ? [{name: module.maplFile, language: 'mapl', content: module.maplContent, readOnly: true}]
        : []
    return [{name: module.prompt.file, language: 'napl' as const, content: prompt, readOnly}, ...machine]
  }, [module.prompt.file, module.maplFile, module.maplContent, prompt, readOnly])

  const langTabs = useMemo<NaplTab[]>(
    () => langFiles.map((file) => ({name: file.name, language: file.language ?? 'napl'})),
    [langFiles],
  )
  const genTabs = useMemo<NaplTab[]>(
    () => genFiles.map((file) => ({name: file.name, language: file.language ?? 'source'})),
    [genFiles],
  )

  const currentLang = langFiles.find((file) => file.name === activeLangFile) ?? langFiles[0]
  const currentGen = genFiles.find((file) => file.name === activeGenFile) ?? genFiles[0]
  const isPromptActive = (currentLang?.language ?? 'napl') === 'napl'
  const currentGenName = currentGen?.name ?? ''

  const onGen = useCallback(() => {
    if (running) {
      engine.pause()
      return
    }
    const firstGenerated = module.files[0]?.path
    if (firstGenerated) setActiveGenFile(firstGenerated)
    void engine.play()
  }, [engine, running, module.files])

  const onScrub = useCallback(
    (position: number) => {
      engine.pause()
      engine.seek(position)
    },
    [engine],
  )

  const onReset = useCallback(() => {
    engine.pause()
    engine.reset()
    setActiveLangFile(module.prompt.file)
    setActiveGenFile(module.files[0]?.path ?? '')
  }, [engine, module.prompt.file, module.files])

  return (
    <div
      className="napl-playground"
      data-testid="napl-playground-root"
      data-playground-root={module.module}
      role="region"
      aria-label="Interactive example"
    >
      {showGen ? (
        <div className={TOOLBAR}>
          <button type="button" className={GEN_BUTTON} onClick={onGen} disabled={!wasmReady || engine.length === 0}>
            {running ? 'Pause' : started && !snapshot?.done ? 'Resume' : 'Generate'}
          </button>
          <button type="button" className={GHOST_BUTTON} onClick={onReset}>
            Reset
          </button>
          <input
            className={SCRUB}
            type="range"
            min={0}
            max={engine.length}
            value={snapshot?.position ?? 0}
            onChange={(event) => onScrub(Number(event.target.value))}
            aria-label="Replay position"
          />
          <span className={STATUS}>
            {wasmReady
              ? `${snapshot?.position ?? 0}/${engine.length}${module.target ? ` · ${module.target}` : ''}`
              : 'loading wasm…'}
          </span>
        </div>
      ) : null}
      <div className="napl-playground dark" data-testid="napl-playground">
        <div className="sr-only" role="status" aria-live="polite" data-prompt-diagnostics="">
          {promptDiagnostics.length > 0
            ? promptDiagnostics.map((diagnostic) => `Line ${diagnostic.line + 1}: ${diagnostic.message}`).join('. ')
            : ''}
        </div>
        <div className="napl-playground__chrome">
          <div className="napl-playground__dots" aria-hidden="true">
            <span />
            <span />
            <span />
          </div>
          <span className="napl-playground__title">{module.module}.napl</span>
        </div>
        <NaplMotionProvider>
          <PlaygroundPanes
            langPane={
              <>
                <NaplFileTabs
                  files={langTabs}
                  activeFile={activeLangFile}
                  label="Prompt and machine layer"
                  controls={langEditorId}
                  onSelect={setActiveLangFile}
                />
                <div
                  id={langEditorId}
                  className="napl-playground__editor"
                  role="region"
                  aria-label={isPromptActive ? 'Prompt' : 'Machine reply'}
                >
                  {currentLang ? (
                    <NaplEditor
                      key={currentLang.name}
                      value={currentLang.content}
                      readOnly={currentLang.readOnly ?? !isPromptActive}
                      language={editorLanguageForFile(currentLang)}
                      theme="dark"
                      diagnostics={isPromptActive ? diagnostics : undefined}
                      hover={isPromptActive ? promptHover : undefined}
                      highlightRanges={isPromptActive ? promptHighlight : []}
                      onChange={(next) => {
                        if (currentLang.name === module.prompt.file) setPrompt(next)
                      }}
                    />
                  ) : null}
                </div>
              </>
            }
            genPane={
              genFiles.length > 0 ? (
                <>
                  <NaplFileTabs
                    files={genTabs}
                    activeFile={currentGenName}
                    label="Generated code"
                    controls={genEditorId}
                    onSelect={setActiveGenFile}
                  />
                  <div id={genEditorId} className="napl-playground__editor" role="region" aria-label="Generated source">
                    {currentGen ? (
                      <NaplEditor
                        key={currentGen.name}
                        value={currentGen.content}
                        readOnly
                        language={editorLanguageForFile(currentGen)}
                        theme="dark"
                        hover={generatedHover}
                        highlightRanges={genHighlight[currentGenName] ?? []}
                      />
                    ) : null}
                  </div>
                </>
              ) : null
            }
          />
        </NaplMotionProvider>
        <div className="napl-playground__margin" data-testid="napl-playground-output">
          <ReplayMargin state={state} compact={compact} />
        </div>
      </div>
    </div>
  )
}
