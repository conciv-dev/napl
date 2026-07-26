import {dirname, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..')

const DIRECTIVE_RE =
  /^(?:@ts-(?:ignore|expect-error|nocheck|check)\b|eslint-(?:disable(?:-line|-next-line)?|enable|env)\b|oxlint-(?:disable(?:-line|-next-line)?|enable)\b|biome-ignore\b|@vitest-environment\b|prettier-ignore\b|oxfmt-ignore\b|@vite-ignore\b|webpack(?:ChunkName|Mode|Prefetch|Preload|Ignore|Include|Exclude)\b|(?:v8|c8|istanbul) ignore\b|@license\b|@preserve\b|[@#]__(?:PURE|NO_SIDE_EFFECTS)__|(?:[@#]\s*)?sourceMappingURL=|(?:global|globals|exported)\b)/

function isDirective(comment) {
  if (comment.type === 'Shebang') return true
  const value = comment.value.trim()
  if (comment.type === 'Block' && value.startsWith('!')) return true
  if (value.startsWith('/ <reference') || value.startsWith('/ <amd')) return true
  return DIRECTIVE_RE.test(value)
}

const APPROVED_REACT_HOOKS = new Set(['useState', 'useEffect', 'useRef'])

const APPROVED_REACT_HOOKS_ALLOWLIST = new Set([
  'apps/site/src/routes/tutorial/$lessonId.tsx',
  'apps/site/src/components/tutorial/tutorial-nav-sheet.tsx',
  'packages/napl-editor/src/napl-editor.tsx',
  'packages/napl-editor/src/playground-shell.tsx',
])

function normalizeAllowlistPath(filename) {
  return filename.split('\\').join('/')
}

function toRepoRelativePath(filename) {
  const normalized = normalizeAllowlistPath(filename)
  const root = normalizeAllowlistPath(REPO_ROOT)
  const prefix = root.endsWith('/') ? root : root + '/'
  if (normalized.startsWith(prefix)) return normalized.slice(prefix.length)
  return normalized
}

function isApprovedReactHooksAllowlisted(filename) {
  return APPROVED_REACT_HOOKS_ALLOWLIST.has(toRepoRelativePath(filename))
}

const ROUTER_NATIVE_URLS_SCOPE_PREFIXES = ['apps/site/', 'packages/']

const ROUTER_NATIVE_URLS_SCOPE_SEGMENTS = ['/apps/site/', '/packages/']

function isRouterNativeUrlsInScope(filename) {
  const relative = toRepoRelativePath(filename)
  for (const prefix of ROUTER_NATIVE_URLS_SCOPE_PREFIXES) {
    if (relative.startsWith(prefix)) return true
  }
  const normalized = normalizeAllowlistPath(filename)
  for (const segment of ROUTER_NATIVE_URLS_SCOPE_SEGMENTS) {
    if (normalized.includes(segment)) return true
  }
  return false
}

function nodeStartOffset(node) {
  if (Array.isArray(node.range)) return node.range[0]
  return node.start
}

function staticPropertyKey(property, computed) {
  if (property === null || typeof property !== 'object') return null
  if (computed === false) {
    if (property.type === 'Identifier') return property.name
    return null
  }
  if (property.type === 'Literal' && typeof property.value === 'string') return property.value
  if (
    property.type === 'TemplateLiteral' &&
    Array.isArray(property.expressions) &&
    property.expressions.length === 0 &&
    Array.isArray(property.quasis) &&
    property.quasis.length === 1
  ) {
    const cooked = property.quasis[0].value?.cooked
    if (typeof cooked === 'string') return cooked
  }
  return null
}

function resolveStaticMemberPath(node) {
  if (node === null || typeof node !== 'object') return null
  if (node.type === 'Identifier') return node.name
  if (node.type === 'MemberExpression') {
    const objectPath = resolveStaticMemberPath(node.object)
    if (objectPath === null) return null
    const key = staticPropertyKey(node.property, node.computed)
    if (key === null) return null
    return `${objectPath}.${key}`
  }
  return null
}

const ROUTER_LOCATION_WRITE_METHODS = new Set(['window.location.assign', 'window.location.replace'])

const ROUTER_BARE_HISTORY_MUTATIONS = new Set(['history.pushState', 'history.replaceState'])

function isWindowLocationWriteTarget(path) {
  return path === 'window.location' || path.startsWith('window.location.')
}

function approvedReactHooksNodeStart(node) {
  if (Array.isArray(node.range)) return node.range[0]
  return node.start
}

function isRequireReactCall(node) {
  return (
    node !== null &&
    typeof node === 'object' &&
    node.type === 'CallExpression' &&
    node.callee &&
    node.callee.type === 'Identifier' &&
    node.callee.name === 'require' &&
    Array.isArray(node.arguments) &&
    node.arguments.length === 1 &&
    node.arguments[0].type === 'Literal' &&
    node.arguments[0].value === 'react'
  )
}

const EM_DASH_RE = /\u2014/g

const EMOJI_RE = /\p{Extended_Pictographic}/gu

const ALLOWED_EMOJI = new Set(['\u{1F9D1}', '\u{1F916}'])

function buildLineStarts(text) {
  const lineStarts = [0]
  for (let index = 0; index < text.length; index++) {
    if (text[index] === '\n') lineStarts.push(index + 1)
  }
  return lineStarts
}

function offsetToLocation(lineStarts, offset) {
  let low = 0
  let high = lineStarts.length - 1
  while (low < high) {
    const mid = (low + high + 1) >> 1
    if (lineStarts[mid] <= offset) low = mid
    else high = mid - 1
  }
  return {line: low + 1, column: offset - lineStarts[low]}
}

const noComments = {
  meta: {
    type: 'suggestion',
    fixable: 'code',
    messages: {noComment: 'Comments are not allowed. Delete it, or make the code self-explanatory.'},
    schema: [],
  },
  createOnce(context) {
    return {
      Program() {
        for (const comment of context.sourceCode.getAllComments()) {
          if (isDirective(comment)) continue
          context.report({
            node: comment,
            messageId: 'noComment',
            fix: (fixer) => fixer.replaceText(comment, ' '),
          })
        }
      },
    }
  },
}

const noEmDash = {
  meta: {
    type: 'problem',
    messages: {noEmDash: 'Em dashes are not allowed. Use a comma, colon, or period.'},
    schema: [],
  },
  createOnce(context) {
    return {
      Program() {
        const text = context.sourceCode.text
        const lineStarts = buildLineStarts(text)
        EM_DASH_RE.lastIndex = 0
        let match = EM_DASH_RE.exec(text)
        while (match !== null) {
          const start = offsetToLocation(lineStarts, match.index)
          const end = offsetToLocation(lineStarts, match.index + match[0].length)
          context.report({loc: {start, end}, messageId: 'noEmDash'})
          match = EM_DASH_RE.exec(text)
        }
      },
    }
  },
}

const noEmoji = {
  meta: {
    type: 'problem',
    messages: {
      noEmoji: 'Emoji are not allowed here. Only the file-extension aliases U+1F9D1 and U+1F916 are permitted.',
    },
    schema: [],
  },
  createOnce(context) {
    return {
      Program() {
        const text = context.sourceCode.text
        const lineStarts = buildLineStarts(text)
        EMOJI_RE.lastIndex = 0
        let match = EMOJI_RE.exec(text)
        while (match !== null) {
          if (!ALLOWED_EMOJI.has(match[0])) {
            const start = offsetToLocation(lineStarts, match.index)
            const end = offsetToLocation(lineStarts, match.index + match[0].length)
            context.report({loc: {start, end}, messageId: 'noEmoji'})
          }
          match = EMOJI_RE.exec(text)
        }
      },
    }
  },
}

const approvedReactHooks = {
  meta: {
    type: 'problem',
    messages: {
      needsApproval:
        'useState/useEffect/useRef require maintainer approval: ask, then record approval by adding this file to the allowlist in tools/oxlint',
    },
    schema: [],
  },
  createOnce(context) {
    let skip = false
    let reactNamespaces = new Set()
    let reported = new Set()
    function reportNode(node) {
      if (skip) return
      const start = approvedReactHooksNodeStart(node)
      if (reported.has(start)) return
      reported.add(start)
      context.report({node, messageId: 'needsApproval'})
    }
    return {
      Program() {
        const filename = context.filename ?? context.physicalFilename ?? ''
        skip = isApprovedReactHooksAllowlisted(filename)
        reactNamespaces = new Set()
        reported = new Set()
      },
      ImportDeclaration(node) {
        if (skip) return
        if (!node.source || node.source.value !== 'react') return
        if (node.importKind === 'type') return
        for (const specifier of node.specifiers ?? []) {
          if (specifier.type === 'ImportNamespaceSpecifier' || specifier.type === 'ImportDefaultSpecifier') {
            if (specifier.local && specifier.local.name) reactNamespaces.add(specifier.local.name)
            continue
          }
          if (specifier.type !== 'ImportSpecifier') continue
          if (specifier.importKind === 'type') continue
          const imported = specifier.imported
          if (imported && imported.type === 'Identifier' && APPROVED_REACT_HOOKS.has(imported.name)) {
            reportNode(imported)
          }
        }
      },
      VariableDeclarator(node) {
        if (skip) return
        if (!isRequireReactCall(node.init)) return
        const id = node.id
        if (!id) return
        if (id.type === 'Identifier') {
          reactNamespaces.add(id.name)
          return
        }
        if (id.type === 'ObjectPattern') {
          for (const property of id.properties ?? []) {
            if (property.type !== 'Property' || property.computed) continue
            const key = property.key
            if (key && key.type === 'Identifier' && APPROVED_REACT_HOOKS.has(key.name)) reportNode(key)
          }
        }
      },
      MemberExpression(node) {
        if (skip) return
        if (node.computed) return
        const object = node.object
        const property = node.property
        if (
          object &&
          object.type === 'Identifier' &&
          reactNamespaces.has(object.name) &&
          property &&
          property.type === 'Identifier' &&
          APPROVED_REACT_HOOKS.has(property.name)
        ) {
          reportNode(property)
        }
      },
    }
  },
}

const routerNativeUrls = {
  meta: {
    type: 'problem',
    messages: {
      locationWrite:
        'Do not write to window.location. Route every URL change through the router navigate API (replace, resetScroll false, hashScrollIntoView false).',
      historyMutation:
        'Do not call history.pushState or history.replaceState. Route every URL change through the router navigate API.',
      historyAccess: 'Do not access window.history. Route every URL change through the router navigate API.',
    },
    schema: [],
  },
  createOnce(context) {
    let inScope = false
    let reported = new Set()
    function report(node, messageId) {
      const start = nodeStartOffset(node)
      if (reported.has(start)) return
      reported.add(start)
      context.report({node, messageId})
    }
    return {
      Program() {
        const filename = context.filename ?? context.physicalFilename ?? ''
        inScope = isRouterNativeUrlsInScope(filename)
        reported = new Set()
      },
      AssignmentExpression(node) {
        if (!inScope) return
        const left = node.left
        if (!left || left.type !== 'MemberExpression') return
        const path = resolveStaticMemberPath(left)
        if (path === null) return
        if (isWindowLocationWriteTarget(path)) report(left, 'locationWrite')
      },
      MemberExpression(node) {
        if (!inScope) return
        const path = resolveStaticMemberPath(node)
        if (path === null) return
        if (path === 'window.history') {
          report(node, 'historyAccess')
          return
        }
        if (ROUTER_LOCATION_WRITE_METHODS.has(path)) {
          report(node, 'locationWrite')
          return
        }
        if (ROUTER_BARE_HISTORY_MUTATIONS.has(path)) report(node, 'historyMutation')
      },
    }
  },
}

export {isApprovedReactHooksAllowlisted, toRepoRelativePath, APPROVED_REACT_HOOKS_ALLOWLIST, isRouterNativeUrlsInScope}

export default {
  meta: {name: 'napl'},
  rules: {
    'no-comments': noComments,
    'no-em-dash': noEmDash,
    'no-emoji': noEmoji,
    'approved-react-hooks': approvedReactHooks,
    'router-native-urls': routerNativeUrls,
  },
}
