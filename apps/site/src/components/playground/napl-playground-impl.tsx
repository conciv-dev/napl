import {
  CHROME,
  DOT,
  DOT_AMBER,
  DOT_GREEN,
  DOT_RED,
  DOTS,
  EDITOR_PANE,
  languageForFilename,
  MARGIN_PANE,
  NaplEditor,
  PLAYGROUND,
  TITLE,
  type EditorDiagnostic,
  type EditorLanguage,
  type HighlightRange,
  type HoverCard,
  type HoverContext,
  type PlaygroundFile,
} from '@napl-lang/editor'
import '@napl-lang/editor/styles.css'
import {useCallback, useId, useMemo, useSyncExternalStore, type ReactElement, type ReactNode} from 'react'
import {parseFrontmatterDiagnostics} from '@/lib/napl-wasm.browser'
import {excerptFromContent, promptHighlightsFor, resolveGeneratedHover, resolvePromptHover} from '@/lib/attribution'
import type {ShowcaseModule} from '@/lib/fixtures'
import {useContainerOrientation} from '@/lib/container-orientation-store'
import {useNaplWasmReady} from '@/lib/use-napl-wasm'
import {useStable} from '@/lib/use-stable'
import {Group, Panel} from 'react-resizable-panels'
import {ReplayMargin} from './replay-margin'
import {NaplMotionProvider} from './napl-motion-provider'
import {NaplResizeHandle} from './napl-resize-handle'
import {NaplFileTabs, type NaplTab} from './napl-file-tabs'
import {createPlaygroundStore} from './playground-store'
import {Button} from '@/components/ui/button'
import {Slider} from '@/components/ui/slider'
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

function PlaygroundPanes({langPane, genPane}: {langPane: ReactNode; genPane: ReactNode | null}): ReactElement {
  const {attach, horizontal} = useContainerOrientation()

  let content: ReactNode
  if (!genPane) {
    content = (
      <div className={PANE} data-pane="language">
        {langPane}
      </div>
    )
  } else if (!horizontal) {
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
    <div className={PANES_HOST} ref={attach}>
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
}

export function NaplPlaygroundClient({
  module,
  compact = false,
  speed = 1,
  showGen = true,
  readOnly = false,
}: NaplPlaygroundClientProps): ReactElement {
  const langEditorId = useId()
  const genEditorId = useId()
  const wasm = useNaplWasmReady()
  const wasmReady = wasm.ready

  const store = useStable(() =>
    createPlaygroundStore(module.session, {
      prompt: module.prompt.content,
      activeLangFile: module.prompt.file,
      defaultLangFile: module.prompt.file,
      defaultGenFile: module.files[0]?.path ?? '',
      speed,
    }),
  )

  const subscribe = useCallback((onChange: () => void) => store.subscribe(onChange), [store])
  const snap = useSyncExternalStore(subscribe, store.getSnapshot, store.getServerSnapshot)
  const {prompt, activeLangFile, activeGenFile, promptHighlight, genHighlight} = snap
  const snapshot = snap.replay

  const state = snapshot.state
  const running = snapshot.playing
  const started = snapshot.position > 0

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
      const grouped: Record<string, HighlightRange[]> = {}
      for (const span of spans) {
        ;(grouped[span.file] ??= []).push(span.lines)
      }
      store.setHighlights(promptHighlightsFor(spans), grouped)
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
        jump: {label: `Go to ${chosen.file}:${chosen.lines[0]} ↵`, onJump: () => store.setActiveGenFile(chosen.file)},
      }
    },
    [wasmReady, module.attributionYaml, module.promptAtGen, module.files, store],
  )

  const generatedHover = useCallback(
    (context: HoverContext): HoverCard | null => {
      if (!wasmReady || !module.attributionYaml) return null
      const current = store.getState()
      const spans = resolveGeneratedHover(
        current.prompt,
        module.attributionYaml,
        module.promptAtGen,
        current.activeGenFile,
        context.line,
      )
      const chosen = spans[0]
      if (!chosen) return null
      store.setHighlights([chosen.promptDocLines], {[current.activeGenFile]: [chosen.lines]})
      return {
        kind: 'card',
        heading: 'Comes from the prompt',
        quote: chosen.sentence || undefined,
        meta: `${module.prompt.file} · lines ${chosen.promptLines[0]}–${chosen.promptLines[1]} · ${chosen.note}`,
        jump: {
          label: `Go to ${module.prompt.file}:${chosen.promptDocLines[0]} ↵`,
          onJump: () => store.setActiveLangFile(module.prompt.file),
        },
      }
    },
    [wasmReady, module.attributionYaml, module.prompt.file, module.promptAtGen, store],
  )

  const editedPaths = useMemo(
    () => new Set(module.session.events.filter((event) => event.type === 'file-edit').map((event) => event.path)),
    [module.session],
  )

  const replaying = snapshot.playing || (snapshot.position > 0 && !snapshot.done)

  const genFiles = useMemo<PlaygroundFile[]>(
    () =>
      module.files.map((file) => ({
        name: file.path,
        language: 'source' as const,
        content: editedPaths.has(file.path) && replaying ? (state.files[file.path] ?? '') : file.content,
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
      store.pause()
      return
    }
    const firstGenerated = module.files[0]?.path
    if (firstGenerated) store.setActiveGenFile(firstGenerated)
    void store.play()
  }, [store, running, module.files])

  const onScrub = useCallback(
    (position: number) => {
      store.seek(position)
    },
    [store],
  )

  const onReset = useCallback(() => {
    store.reset()
  }, [store])

  return (
    <div
      className={PLAYGROUND}
      data-napl-surface
      data-testid="napl-playground-root"
      data-playground-root={module.module}
      role="region"
      aria-label="Interactive example"
    >
      {showGen ? (
        <div className={TOOLBAR}>
          <Button type="button" className={GEN_BUTTON} onClick={onGen} disabled={!wasmReady || store.length === 0}>
            {running ? 'Pause' : started && !snapshot.done ? 'Resume' : 'Generate'}
          </Button>
          <Button type="button" className={GHOST_BUTTON} onClick={onReset}>
            Reset
          </Button>
          <Slider
            className={SCRUB}
            min={0}
            max={store.length}
            value={[snapshot.position]}
            onValueChange={(value) => onScrub(Array.isArray(value) ? (value[0] ?? 0) : value)}
            aria-label="Replay position"
          />
          <span className={STATUS}>
            {wasm.failed ? (
              <Button type="button" className={GHOST_BUTTON} onClick={wasm.retry}>
                Reload language server
              </Button>
            ) : wasmReady ? (
              `${snapshot.position}/${store.length}${module.target ? ` · ${module.target}` : ''}`
            ) : (
              'loading language server…'
            )}
          </span>
        </div>
      ) : null}
      <div className={`${PLAYGROUND} dark`} data-napl-surface data-testid="napl-playground">
        <div className="sr-only" role="status" aria-live="polite" data-prompt-diagnostics="">
          {promptDiagnostics.length > 0
            ? promptDiagnostics.map((diagnostic) => `Line ${diagnostic.line + 1}: ${diagnostic.message}`).join('. ')
            : ''}
        </div>
        <div className={CHROME}>
          <div className={DOTS} aria-hidden="true">
            <span className={`${DOT} ${DOT_RED}`} />
            <span className={`${DOT} ${DOT_AMBER}`} />
            <span className={`${DOT} ${DOT_GREEN}`} />
          </div>
          <span className={TITLE}>{module.module}.napl</span>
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
                  onSelect={store.setActiveLangFile}
                />
                <div
                  id={langEditorId}
                  className={EDITOR_PANE}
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
                        if (currentLang.name === module.prompt.file) store.setPrompt(next)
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
                    onSelect={store.setActiveGenFile}
                  />
                  <div id={genEditorId} className={EDITOR_PANE} role="region" aria-label="Generated source">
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
        <div className={MARGIN_PANE} data-testid="napl-playground-output">
          <ReplayMargin state={state} compact={compact} />
        </div>
      </div>
    </div>
  )
}
