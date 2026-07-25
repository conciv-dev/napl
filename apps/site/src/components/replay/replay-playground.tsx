import {useCallback, useEffect, useMemo, useRef, useState, type ReactElement} from 'react'
import {
  createReplayPlayer,
  PlaygroundShell,
  runChecks,
  type AttributionSelection,
  type CheckInput,
  type CheckResult,
  type CommandArgs,
  type CommandOutcome,
  type HighlightRange,
  type HoverContext,
  type HoverResult,
  type NoMatchNotice,
  type PlayedEdge,
  type PlaygroundFile,
  type ReplayCommandId,
  type ReplayFixture,
  type ResultClass,
  type TutorialCheck,
} from '@napl-lang/editor'
import '@napl-lang/editor/styles.css'
import {Play, RotateCcw, Trash2} from 'lucide-react'
import {ensureNaplWasm, parseFrontmatterDiagnostics} from '@/lib/napl-wasm.browser'
import {Button} from '@/components/ui/button'
import {ObjectiveBar} from '@/components/tutorial/objective-bar'
import {
  regionAtGeneratedLine,
  regionAtPromptLine,
  regionsForNode,
  selectionForRegion,
  type ReplaySelectionRegion,
} from '@/lib/replay-selection'
import {cn} from '@/lib/utils'

export interface ReplayPlaygroundProps {
  fixture: ReplayFixture
  checks: TutorialCheck[]
  objective: string
  regions?: ReplaySelectionRegion[]
}

interface HighlightTarget {
  file: string
  ranges: HighlightRange[]
}

interface CommandOption {
  key: string
  commandId: ReplayCommandId
  args: CommandArgs
  label: string
  ariaLabel: string
}

const VERB: Record<ReplayCommandId, string> = {
  gen: 'Run gen',
  'gen-force': 'Run gen (force)',
  reconcile: 'Reconcile',
}

const commandOptions = (fixture: ReplayFixture): CommandOption[] => {
  const seen = new Map<string, CommandOption>()
  for (const edge of fixture.edges) {
    const key = `${edge.commandId} ${edge.canonicalArgs}`
    if (seen.has(key)) continue
    const target = edge.args.target
    seen.set(key, {
      key,
      commandId: edge.commandId,
      args: edge.args,
      label: `${VERB[edge.commandId]} on ${target}`,
      ariaLabel: `${VERB[edge.commandId]} on ${target}`,
    })
  }
  return [...seen.values()]
}

const isPromptName = (name: string): boolean => name.endsWith('.napl') || name.endsWith('.\u{1F9D1}')

const toPlaygroundFiles = (files: Record<string, string>): PlaygroundFile[] =>
  Object.keys(files)
    .toSorted()
    .map((name) => ({
      name,
      language: isPromptName(name) ? 'napl' : 'source',
      content: files[name] ?? '',
      readOnly: !isPromptName(name),
    }))

const changedPaths = (before: Record<string, string>, after: Record<string, string>): string[] => {
  const paths = new Set([...Object.keys(before), ...Object.keys(after)])
  const changed: string[] = []
  for (const path of paths) {
    if (before[path] !== after[path]) changed.push(path)
  }
  return changed.toSorted()
}

const RESULT_HEADING: Record<ResultClass, string> = {
  ok: 'Recorded reply',
  noop: 'No change to reconcile',
  error: 'Gate error',
}

function ResultView({outcome, generated}: {outcome: CommandOutcome; generated: string[]}): ReactElement {
  if (!outcome.matched) return <NoMatchView notice={outcome.notice} />
  const result = outcome.result
  const body = result.class === 'error' ? result.stderr : result.stdout
  return (
    <div className="flex flex-col gap-3 p-4 text-sm">
      <div className="flex items-center gap-2">
        <span
          className={cn(
            'rounded-full px-2 py-0.5 text-[11px] font-semibold uppercase tracking-wide',
            result.class === 'error'
              ? 'bg-rose-500/15 text-rose-600 dark:text-rose-400'
              : result.class === 'noop'
                ? 'bg-amber-500/15 text-amber-600 dark:text-amber-400'
                : 'bg-emerald-500/15 text-emerald-600 dark:text-emerald-400',
          )}
        >
          {RESULT_HEADING[result.class]}
        </span>
      </div>
      <p className="whitespace-pre-wrap font-mono text-[13px] leading-relaxed text-fd-foreground">{body}</p>
      {result.class === 'ok' && generated.length > 0 ? (
        <div className="flex flex-col gap-1">
          <span className="text-[11px] font-semibold uppercase tracking-wide text-fd-muted-foreground">
            Generated files
          </span>
          <ul className="flex flex-col gap-0.5">
            {generated.map((path) => (
              <li key={path} className="font-mono text-[13px] text-fd-foreground">
                {path}
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </div>
  )
}

function NoMatchView({notice}: {notice: NoMatchNotice}): ReactElement {
  return (
    <div className="flex flex-col gap-2 p-4 text-sm" role="status">
      <span className="text-[11px] font-semibold uppercase tracking-wide text-fd-muted-foreground">
        No recorded run for this state
      </span>
      <p className="text-fd-muted-foreground">
        This workspace is not one the recording visited, so there is nothing authentic to show. These files differ from
        the nearest recorded state:
      </p>
      {notice.divergingFiles.length > 0 ? (
        <ul className="flex flex-col gap-0.5">
          {notice.divergingFiles.map((path) => (
            <li key={path} className="font-mono text-[13px] text-fd-foreground">
              {path}
            </li>
          ))}
        </ul>
      ) : (
        <p className="font-mono text-[13px] text-fd-foreground">the whole workspace</p>
      )}
    </div>
  )
}

function PlayedTrail({played}: {played: PlayedEdge[]}): ReactElement | null {
  if (played.length === 0) return null
  return (
    <ol className="flex flex-wrap items-center gap-1.5 text-[12px]" aria-label="Commands played this session">
      {played.map((edge, index) => (
        <li
          key={`${edge.edgeId}-${index}`}
          className="rounded-md border border-fd-border bg-fd-card px-2 py-0.5 font-mono text-fd-muted-foreground"
        >
          {index + 1}. {edge.commandId}
        </li>
      ))}
    </ol>
  )
}

export function ReplayPlayground({fixture, checks, objective, regions = []}: ReplayPlaygroundProps): ReactElement {
  const player = useMemo(() => createReplayPlayer(fixture), [fixture])
  const options = useMemo(() => commandOptions(fixture), [fixture])

  const [files, setFiles] = useState<Record<string, string>>(() => player.files())
  const [played, setPlayed] = useState<PlayedEdge[]>(() => player.played())
  const [currentNodeId, setCurrentNodeId] = useState<string>(() => player.currentNodeId())
  const [outcome, setOutcome] = useState<CommandOutcome | null>(null)
  const [generated, setGenerated] = useState<string[]>([])
  const [activeFile, setActiveFile] = useState<string>(() => {
    const names = Object.keys(player.files())
    return names.find(isPromptName) ?? names[0] ?? ''
  })
  const [selection, setSelection] = useState<AttributionSelection | null>(null)
  const [highlight, setHighlight] = useState<HighlightTarget | null>(null)
  const [wasmReady, setWasmReady] = useState(false)

  useEffect(() => {
    let active = true
    void ensureNaplWasm().then(() => {
      if (active) setWasmReady(true)
    })
    return () => {
      active = false
    }
  }, [])

  const clearSelection = useCallback(() => {
    setSelection(null)
    setHighlight(null)
  }, [])

  const sync = useCallback(() => {
    setFiles(player.files())
    setPlayed(player.played())
    setCurrentNodeId(player.currentNodeId())
  }, [player])

  const input = useMemo<CheckInput>(
    () => ({
      files,
      diagnostics: [],
      frontmatter: null,
      mapl: [],
      lastRun: played.length > 0 ? {engine: 'replay', completed: true} : null,
      editedSinceSolve: true,
      replay: {startNodeId: player.startNodeId, currentNodeId, played},
      selection,
      attributions: fixture.attributions,
    }),
    [files, played, currentNodeId, player.startNodeId, selection, fixture.attributions],
  )

  const results = useMemo<CheckResult[]>(() => runChecks(checks, input), [checks, input])

  const traceResult = useMemo<CheckResult | null>(() => {
    if (!selection) return null
    const traceCheck: TutorialCheck = {
      kind: 'attribution-selected',
      id: 'replay-trace',
      label: 'Selected generated range traces to its prompt sentence',
      generatedRangeId: selection.generatedRangeId,
      promptSentenceId: selection.promptSentenceId,
      genId: selection.genId,
    }
    return runChecks([traceCheck], input)[0] ?? null
  }, [selection, input])

  const complete = results.length > 0 && results.every((result) => result.pass)

  const runOption = useCallback(
    (option: CommandOption) => {
      const before = player.files()
      const next = player.runCommand(option.commandId, option.args)
      setOutcome(next)
      setGenerated(next.matched ? changedPaths(before, player.files()) : [])
      clearSelection()
      sync()
    },
    [player, sync, clearSelection],
  )

  const handleFileChange = useCallback(
    (name: string, content: string) => {
      player.mutate({[name]: content})
      clearSelection()
      sync()
    },
    [player, sync, clearSelection],
  )

  const handleDelete = useCallback(
    (name: string) => {
      player.mutate({[name]: null})
      setOutcome(null)
      setGenerated([])
      clearSelection()
      sync()
    },
    [player, sync, clearSelection],
  )

  const handleReset = useCallback(() => {
    player.reset()
    setOutcome(null)
    setGenerated([])
    clearSelection()
    const names = Object.keys(player.files())
    setActiveFile(names.find(isPromptName) ?? names[0] ?? '')
    sync()
  }, [player, sync, clearSelection])

  const playgroundFiles = useMemo<PlaygroundFile[]>(() => toPlaygroundFiles(files), [files])

  const diagnostics = useCallback(
    (content: string) => (wasmReady ? parseFrontmatterDiagnostics(content) : []),
    [wasmReady],
  )

  const activeExists = playgroundFiles.some((file) => file.name === activeFile)
  const resolvedActive = activeExists ? activeFile : (playgroundFiles[0]?.name ?? '')
  const promptFile = useMemo(
    () => playgroundFiles.find((file) => isPromptName(file.name))?.name ?? '',
    [playgroundFiles],
  )
  const generatedFiles = useMemo(() => playgroundFiles.filter((file) => !isPromptName(file.name)), [playgroundFiles])
  const nodeRegions = useMemo(() => regionsForNode(regions, currentNodeId), [regions, currentNodeId])

  const activeFileRef = useRef(resolvedActive)
  activeFileRef.current = resolvedActive
  const promptFileRef = useRef(promptFile)
  promptFileRef.current = promptFile
  const nodeRegionsRef = useRef(nodeRegions)
  nodeRegionsRef.current = nodeRegions

  const applySelection = useCallback((region: ReplaySelectionRegion, focus: 'prompt' | 'generated') => {
    setSelection(selectionForRegion(region))
    if (focus === 'prompt') {
      setActiveFile(promptFileRef.current)
      setHighlight({file: promptFileRef.current, ranges: [region.promptLines]})
    } else {
      setActiveFile(region.file)
      setHighlight({file: region.file, ranges: [region.genLines]})
    }
  }, [])

  const hover = useCallback(
    (context: HoverContext): HoverResult => {
      const active = activeFileRef.current
      const prompt = promptFileRef.current
      const docLine = context.line + 1
      if (active === prompt) {
        const region = regionAtPromptLine(nodeRegionsRef.current, docLine)
        if (!region) return null
        return {
          kind: 'card',
          heading: 'Traced to generated code',
          quote: region.sentence,
          meta: `${region.file} · lines ${region.genLines[0]}–${region.genLines[1]} · ${region.note}`,
          jump: {
            label: `Go to ${region.file}:${region.genLines[0]} ↵`,
            onJump: () => applySelection(region, 'generated'),
          },
        }
      }
      const region = regionAtGeneratedLine(nodeRegionsRef.current, active, docLine)
      if (!region) return null
      return {
        kind: 'card',
        heading: 'Comes from the prompt',
        quote: region.sentence,
        meta: `${prompt} · lines ${region.promptLines[0]}–${region.promptLines[1]} · ${region.note}`,
        jump: {
          label: `Go to ${prompt}:${region.promptLines[0]} ↵`,
          onJump: () => applySelection(region, 'prompt'),
        },
      }
    },
    [applySelection],
  )

  const selectionEnabled = regions.length > 0
  const highlightRanges = highlight && highlight.file === resolvedActive ? highlight.ranges : []

  return (
    <div className="flex flex-col gap-3">
      <ObjectiveBar objective={objective} results={results} complete={complete} readingLesson={false} />
      <div className="flex flex-wrap items-center gap-2">
        {options.map((option) => (
          <Button
            key={option.key}
            type="button"
            variant="outline"
            size="sm"
            aria-label={option.ariaLabel}
            onClick={() => runOption(option)}
          >
            <Play />
            {option.label}
          </Button>
        ))}
        {generatedFiles.map((file) => (
          <Button
            key={`delete-${file.name}`}
            type="button"
            variant="ghost"
            size="sm"
            aria-label={`Delete ${file.name}`}
            onClick={() => handleDelete(file.name)}
          >
            <Trash2 />
            Delete {file.name}
          </Button>
        ))}
        <Button type="button" variant="ghost" size="sm" aria-label="Reset workspace" onClick={handleReset}>
          <RotateCcw />
          Reset workspace
        </Button>
      </div>
      <PlaygroundShell
        title="replay"
        files={playgroundFiles}
        activeFile={resolvedActive}
        theme="dark"
        onActiveFileChange={setActiveFile}
        onFileChange={handleFileChange}
        diagnostics={diagnostics}
        hover={selectionEnabled ? hover : undefined}
        highlightRanges={highlightRanges}
        output={
          outcome ? (
            <ResultView outcome={outcome} generated={generated} />
          ) : (
            <div className="p-4 text-sm text-fd-muted-foreground">
              Pick a command above to play its recorded run. Edit the prompt to move the workspace off a recorded state.
            </div>
          )
        }
      />
      {selection ? (
        <div
          role="status"
          className="rounded-md border border-fd-border bg-fd-card px-3 py-2 text-sm text-fd-muted-foreground"
        >
          {traceResult?.pass
            ? 'This generated range traces to the prompt sentence you selected.'
            : 'This selection no longer matches a recorded trace.'}
        </div>
      ) : null}
      <PlayedTrail played={played} />
    </div>
  )
}
