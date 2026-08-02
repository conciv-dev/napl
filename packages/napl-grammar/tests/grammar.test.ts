import {readFile} from 'node:fs/promises'
import {fileURLToPath} from 'node:url'
import {createHighlighter, type HighlighterGeneric} from 'shiki'
import {describe, expect, it} from 'vitest'
import {loadNaplLanguages, maplLanguage, naplHelpLanguage, naplLanguage} from '../src/index.ts'
import {findPromptFile} from '../../../tools/test-support/find-prompt.ts'

const repoFile = (path: string): string => fileURLToPath(new URL(`../../../${path}`, import.meta.url))

const promptFile = (moduleName: string): string => {
  const found = findPromptFile(repoFile('crates'), moduleName)
  if (!found) {
    throw new Error(`could not locate the ${moduleName} prompt under crates/`)
  }
  return found
}

const tutorialShapedPrompt = [
  '---',
  'module: auth/session',
  'targets: [typescript]',
  'tests:',
  '  - name: expired token rejected',
  '    given: { token: expired }',
  '    expect: { error: SESSION_EXPIRED }',
  '  - name: refreshing extends the session',
  '    given: { token: valid, action: refresh }',
  '    expect: { expiresInSeconds: 1800 }',
  '---',
  '# Session',
  '',
  'Manage user sessions. Sessions expire after 30 minutes of inactivity.',
  '',
].join('\n')

describe('NAPL TextMate grammars', () => {
  it('tokenizes real NAPL frontmatter and Markdown with semantic scopes', async () => {
    const source = await readFile(promptFile('agent'), 'utf8')
    const highlighter = (await createHighlighter({
      themes: ['github-dark'],
      langs: ['yaml', 'markdown'],
    })) as unknown as HighlighterGeneric<string, string>

    await loadNaplLanguages(highlighter)

    const tokens = highlighter.codeToTokensBase(source, {
      lang: '🧑',
      theme: 'github-dark',
      includeExplanation: true,
    })
    const selected = tokens
      .flat()
      .filter((token) => ['module', 'given', 'expect', '# agent: the forwarding verb'].includes(token.content))
      .map((token) => ({
        content: token.content,
        color: token.color,
        scopes: token.explanation?.flatMap((item) => item.scopes.map((scope) => scope.scopeName)),
      }))

    expect(selected).toMatchInlineSnapshot(`
      [
        {
          "color": "#85E89D",
          "content": "module",
          "scopes": [
            "source.napl",
            "meta.embedded.block.yaml",
            "entity.name.tag.frontmatter.napl",
          ],
        },
        {
          "color": "#79B8FF",
          "content": "# agent: the forwarding verb",
          "scopes": [
            "source.napl",
            "markup.heading.markdown",
            "heading.1.markdown",
            "punctuation.definition.heading.markdown",
            "source.napl",
            "markup.heading.markdown",
            "heading.1.markdown",
            "source.napl",
            "markup.heading.markdown",
            "heading.1.markdown",
            "entity.name.section.markdown",
          ],
        },
      ]
    `)
    expect(highlighter.getLoadedLanguages()).toContain('🧑')
    highlighter.dispose()
  })

  it('tokenizes frontmatter test blocks with semantic scopes (tutorial-shaped source; ::: test fence scoping is a docketed gap)', async () => {
    const highlighter = (await createHighlighter({
      themes: ['github-dark'],
      langs: ['yaml', 'markdown'],
    })) as unknown as HighlighterGeneric<string, string>

    await loadNaplLanguages(highlighter)

    const tokens = highlighter.codeToTokensBase(tutorialShapedPrompt, {
      lang: '🧑',
      theme: 'github-dark',
      includeExplanation: true,
    })
    const selected = tokens
      .flat()
      .filter((token) => ['module', 'tests', 'given', 'expect', '# Session'].includes(token.content))
      .map((token) => ({
        content: token.content,
        color: token.color,
        scopes: token.explanation?.flatMap((item) => item.scopes.map((scope) => scope.scopeName)),
      }))

    expect(selected).toMatchInlineSnapshot(`
      [
        {
          "color": "#85E89D",
          "content": "module",
          "scopes": [
            "source.napl",
            "meta.embedded.block.yaml",
            "entity.name.tag.frontmatter.napl",
          ],
        },
        {
          "color": "#85E89D",
          "content": "tests",
          "scopes": [
            "source.napl",
            "meta.embedded.block.yaml",
            "entity.name.tag.frontmatter.napl",
          ],
        },
        {
          "color": "#F97583",
          "content": "given",
          "scopes": [
            "source.napl",
            "meta.embedded.block.yaml",
            "keyword.control.test-block.napl",
          ],
        },
        {
          "color": "#F97583",
          "content": "expect",
          "scopes": [
            "source.napl",
            "meta.embedded.block.yaml",
            "keyword.control.test-block.napl",
          ],
        },
        {
          "color": "#F97583",
          "content": "given",
          "scopes": [
            "source.napl",
            "meta.embedded.block.yaml",
            "keyword.control.test-block.napl",
          ],
        },
        {
          "color": "#F97583",
          "content": "expect",
          "scopes": [
            "source.napl",
            "meta.embedded.block.yaml",
            "keyword.control.test-block.napl",
          ],
        },
        {
          "color": "#79B8FF",
          "content": "# Session",
          "scopes": [
            "source.napl",
            "markup.heading.markdown",
            "heading.1.markdown",
            "punctuation.definition.heading.markdown",
            "source.napl",
            "markup.heading.markdown",
            "heading.1.markdown",
            "source.napl",
            "markup.heading.markdown",
            "heading.1.markdown",
            "entity.name.section.markdown",
          ],
        },
      ]
    `)
    expect(highlighter.getLoadedLanguages()).toContain('🧑')
    highlighter.dispose()
  })

  it('tokenizes every MAPL severity kind with distinct scopes and colors', async () => {
    const source = [
      'module: sample',
      'target: rust',
      'entries:',
      '  - promptLines:',
      '      - 1',
      '      - 4',
      '    kind: ambiguity',
      '    message: Two readings of the spec were possible.',
      '  - promptLines:',
      '      - 6',
      '      - 9',
      '    kind: assumption',
      '    message: Pinned the behavior via the worked example.',
      '  - promptLines:',
      '      - 11',
      '      - 14',
      '    kind: no-op',
      '    message: No edits made, existing code already satisfies the prompt.',
      '  - promptLines:',
      '      - 16',
      '      - 19',
      '    kind: note',
      '    message: A subtle but load-bearing detail worth confirming.',
      '',
    ].join('\n')
    const highlighter = (await createHighlighter({
      themes: ['github-dark'],
      langs: ['yaml'],
    })) as unknown as HighlighterGeneric<string, string>

    await highlighter.loadLanguage(maplLanguage, naplLanguage)

    const tokens = highlighter.codeToTokensBase(source, {
      lang: '🤖',
      theme: 'github-dark',
      includeExplanation: true,
    })
    const selected = tokens
      .flat()
      .filter((token) => ['ambiguity', 'assumption', 'no-op', 'note'].includes(token.content))
      .map((token) => ({
        content: token.content,
        color: token.color,
        scopes: token.explanation?.flatMap((item) => item.scopes.map((scope) => scope.scopeName)),
      }))

    expect(selected).toMatchInlineSnapshot(`
      [
        {
          "color": "#FDAEB7",
          "content": "ambiguity",
          "scopes": [
            "source.mapl",
            "invalid.illegal.ambiguity.mapl",
          ],
        },
        {
          "color": "#FFAB70",
          "content": "assumption",
          "scopes": [
            "source.mapl",
            "markup.changed.warning.machine-margin.mapl",
          ],
        },
        {
          "color": "#FFAB70",
          "content": "no-op",
          "scopes": [
            "source.mapl",
            "markup.changed.warning.machine-margin.mapl",
          ],
        },
        {
          "color": "#79B8FF",
          "content": "note",
          "scopes": [
            "source.mapl",
            "markup.inline.raw.info.machine-margin.mapl",
          ],
        },
      ]
    `)
    expect(new Set(selected.map((token) => token.color)).size).toBe(3)
    expect(highlighter.getLoadedLanguages()).toContain('🤖')
    highlighter.dispose()
  })

  it('tokenizes clap-style CLI help text with distinct scopes for each token tier', async () => {
    const source = [
      'Usage: napl watch [OPTIONS] <TARGET>',
      '',
      'Arguments:',
      '  <TARGET>  Target language (e.g. typescript, react)',
      '',
      'Options:',
      '  -m, --module <MODULE>      Scope the run to a single module by name',
      '      --debounce <DEBOUNCE>  Debounce window in milliseconds [default: 400]',
      '      --once                 Process the currently-pending changes once, then exit',
      '      --path <PATH>          Avoid [drift] with the <documentation>; use -hyphen here',
    ].join('\n')
    const highlighter = (await createHighlighter({
      themes: ['github-dark'],
      langs: [],
    })) as unknown as HighlighterGeneric<string, string>

    await highlighter.loadLanguage(naplHelpLanguage)

    const tokens = highlighter.codeToTokensBase(source, {
      lang: 'napl-help',
      theme: 'github-dark',
      includeExplanation: true,
    })
    const flat = tokens.flat()
    const selected = flat
      .filter((token) =>
        ['Usage', 'napl watch', '--module', '<TARGET>', '400', '[OPTIONS]', '-m'].includes(token.content),
      )
      .map((token) => ({
        content: token.content,
        color: token.color,
        scopes: token.explanation?.flatMap((item) => item.scopes.map((scope) => scope.scopeName)),
      }))

    expect(selected).toMatchInlineSnapshot(`
      [
        {
          "color": "#F97583",
          "content": "Usage",
          "scopes": [
            "source.napl-help",
            "keyword.control.section.napl-help",
          ],
        },
        {
          "color": "#B392F0",
          "content": "napl watch",
          "scopes": [
            "source.napl-help",
            "entity.name.function.command.napl-help",
          ],
        },
        {
          "color": "#85E89D",
          "content": "[OPTIONS]",
          "scopes": [
            "source.napl-help",
            "entity.name.tag.bracket.napl-help",
          ],
        },
        {
          "color": "#FFAB70",
          "content": "<TARGET>",
          "scopes": [
            "source.napl-help",
            "variable.parameter.placeholder.napl-help",
          ],
        },
        {
          "color": "#FFAB70",
          "content": "<TARGET>",
          "scopes": [
            "source.napl-help",
            "variable.parameter.placeholder.napl-help",
          ],
        },
        {
          "color": "#79B8FF",
          "content": "-m",
          "scopes": [
            "source.napl-help",
            "support.function.flag.napl-help",
          ],
        },
        {
          "color": "#79B8FF",
          "content": "--module",
          "scopes": [
            "source.napl-help",
            "support.function.flag.napl-help",
          ],
        },
        {
          "color": "#9ECBFF",
          "content": "400",
          "scopes": [
            "source.napl-help",
            "string.unquoted.default-value.napl-help",
          ],
        },
      ]
    `)
    expect(new Set(selected.map((token) => token.color)).size).toBe(6)
    expect(highlighter.getLoadedLanguages()).toContain('napl-help')

    const proseToken = flat.find((token) => token.content.includes('[drift]'))
    expect(proseToken?.content).toBe('          Avoid [drift] with the <documentation>; use -hyphen here')
    expect(proseToken?.explanation?.flatMap((item) => item.scopes.map((scope) => scope.scopeName))).toEqual([
      'source.napl-help',
    ])

    highlighter.dispose()
  })

  it('resolves the lowercase napl and mapl aliases after loading', async () => {
    const highlighter = (await createHighlighter({
      themes: ['github-dark'],
      langs: ['yaml', 'markdown'],
    })) as unknown as HighlighterGeneric<string, string>

    await loadNaplLanguages(highlighter)

    expect(naplLanguage.aliases).toContain('napl')
    expect(maplLanguage.aliases).toContain('mapl')

    const loaded = highlighter.getLoadedLanguages()
    expect(loaded).toContain('napl')
    expect(loaded).toContain('mapl')

    const naplTokens = highlighter.codeToTokensBase('module: sample\n', {
      lang: 'napl',
      theme: 'github-dark',
    })
    expect(naplTokens.flat().length).toBeGreaterThan(0)

    const maplTokens = highlighter.codeToTokensBase('module: sample\n', {
      lang: 'mapl',
      theme: 'github-dark',
    })
    expect(maplTokens.flat().length).toBeGreaterThan(0)

    highlighter.dispose()
  })

  it('registers napl-help via the aggregate loadNaplLanguages() loader', async () => {
    const source = ['Usage: napl gen <TARGET>', '', 'Options:', '  -f, --force  Overwrite existing files'].join('\n')
    const highlighter = (await createHighlighter({
      themes: ['github-dark'],
      langs: [],
    })) as unknown as HighlighterGeneric<string, string>

    await loadNaplLanguages(highlighter)

    expect(highlighter.getLoadedLanguages()).toContain('napl-help')

    const tokens = highlighter.codeToTokensBase(source, {
      lang: 'napl-help',
      theme: 'github-dark',
      includeExplanation: true,
    })
    const flagToken = tokens.flat().find((token) => token.content === '--force')

    expect(flagToken?.color).toBe('#79B8FF')
    expect(flagToken?.explanation?.flatMap((item) => item.scopes.map((scope) => scope.scopeName))).toEqual([
      'source.napl-help',
      'support.function.flag.napl-help',
    ])

    highlighter.dispose()
  })
})
