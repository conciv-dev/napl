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
  'apps/site/src/components/reference/reference-hover.tsx',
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

const TAILWIND_ONLY_SCOPE_PREFIXES = ['apps/site/', 'packages/']

const TAILWIND_ONLY_SCOPE_SEGMENTS = ['/apps/site/', '/packages/']

function isTailwindOnlyInScope(filename) {
  const relative = toRepoRelativePath(filename)
  for (const prefix of TAILWIND_ONLY_SCOPE_PREFIXES) {
    if (relative.startsWith(prefix)) return true
  }
  const normalized = normalizeAllowlistPath(filename)
  for (const segment of TAILWIND_ONLY_SCOPE_SEGMENTS) {
    if (normalized.includes(segment)) return true
  }
  return false
}

function isClassesModuleFile(filename) {
  const basename = normalizeAllowlistPath(filename).split('/').pop() ?? ''
  return basename.endsWith('-classes.ts')
}

const TAILWIND_UTILITY_ROOTS = new Set([
  'aspect',
  'container',
  'columns',
  'break',
  'box',
  'float',
  'clear',
  'isolate',
  'object',
  'overflow',
  'overscroll',
  'static',
  'fixed',
  'absolute',
  'relative',
  'sticky',
  'inset',
  'top',
  'right',
  'bottom',
  'left',
  'start',
  'end',
  'visible',
  'invisible',
  'collapse',
  'z',
  'hidden',
  'block',
  'inline',
  'flex',
  'grid',
  'table',
  'caption',
  'contents',
  'flow',
  'basis',
  'grow',
  'shrink',
  'order',
  'col',
  'row',
  'auto',
  'gap',
  'justify',
  'content',
  'items',
  'self',
  'place',
  'space',
  'p',
  'px',
  'py',
  'pt',
  'pr',
  'pb',
  'pl',
  'ps',
  'pe',
  'm',
  'mx',
  'my',
  'mt',
  'mr',
  'mb',
  'ml',
  'ms',
  'me',
  'w',
  'h',
  'size',
  'min',
  'max',
  'font',
  'text',
  'tracking',
  'leading',
  'list',
  'placeholder',
  'decoration',
  'underline',
  'overline',
  'line',
  'indent',
  'align',
  'whitespace',
  'hyphens',
  'uppercase',
  'lowercase',
  'capitalize',
  'normal',
  'italic',
  'ordinal',
  'tabular',
  'truncate',
  'antialiased',
  'subpixel',
  'prose',
  'not',
  'bg',
  'from',
  'via',
  'to',
  'gradient',
  'border',
  'divide',
  'outline',
  'ring',
  'rounded',
  'shadow',
  'opacity',
  'mix',
  'blend',
  'blur',
  'brightness',
  'contrast',
  'drop',
  'grayscale',
  'hue',
  'invert',
  'saturate',
  'sepia',
  'backdrop',
  'filter',
  'transition',
  'duration',
  'ease',
  'delay',
  'animate',
  'will',
  'scale',
  'rotate',
  'translate',
  'skew',
  'transform',
  'origin',
  'perspective',
  'accent',
  'appearance',
  'cursor',
  'caret',
  'pointer',
  'resize',
  'scroll',
  'snap',
  'touch',
  'select',
  'user',
  'fill',
  'stroke',
  'sr',
  'dark',
  'group',
  'peer',
  'marker',
])

const TAILWIND_KNOWN_FULL = new Set(['fd-prose'])

function splitTailwindSegments(token) {
  const segments = []
  let depth = 0
  let start = 0
  for (let index = 0; index < token.length; index += 1) {
    const ch = token[index]
    if (ch === '[' || ch === '(') depth += 1
    else if (ch === ']' || ch === ')') depth -= 1
    else if (ch === ':' && depth === 0) {
      segments.push(token.slice(start, index))
      start = index + 1
    }
  }
  segments.push(token.slice(start))
  return segments
}

const VARIANT_RE = /^@?[a-z0-9][a-z0-9-]*(-\[[^\]]*\])?(-\([^)]*\))?(\/[a-z0-9-]+)?$/

function isValidTailwindVariant(variant) {
  if (variant === '') return false
  if (variant === '*' || variant === '**') return true
  if (variant[0] === '[' && variant[variant.length - 1] === ']') return true
  return VARIANT_RE.test(variant)
}

function isValidTailwindUtility(utility) {
  let base = utility
  while (base.startsWith('!')) base = base.slice(1)
  while (base.endsWith('!')) base = base.slice(0, -1)
  if (base === '') return false
  if (base.startsWith('cm-')) return true
  if (base.startsWith('-')) base = base.slice(1)
  if (base === '') return false
  if (base[0] === '[') return base[base.length - 1] === ']'
  if (base.includes('__')) return false
  let cut = base.length
  for (const marker of ['[', '(', '/']) {
    const idx = base.indexOf(marker)
    if (idx !== -1 && idx < cut) cut = idx
  }
  let head = base.slice(0, cut)
  if (head.endsWith('-')) head = head.slice(0, -1)
  if (head === '') return false
  if (head.includes('--')) return false
  if (TAILWIND_KNOWN_FULL.has(head)) return true
  return TAILWIND_UTILITY_ROOTS.has(head.split('-')[0])
}

function isAllowedClassToken(token) {
  if (token === '') return true
  const segments = splitTailwindSegments(token)
  for (let index = 0; index < segments.length - 1; index += 1) {
    if (!isValidTailwindVariant(segments[index])) return false
  }
  return isValidTailwindUtility(segments[segments.length - 1])
}

function isCustomClassToken(token) {
  if (token === '') return false
  return !isAllowedClassToken(token)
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

const tailwindOnlyClassNames = {
  meta: {
    type: 'problem',
    messages: {
      customClass:
        'className may only use Tailwind utilities or .cm-* classes. Custom class "{{token}}" is banned: use a Tailwind utility or an arbitrary value (bg-[var(--napl-bg)]); the --napl-* palette lives on [data-napl-surface] in packages/napl-editor/src/styles.css.',
    },
    schema: [],
  },
  createOnce(context) {
    let inScope = false
    let reported = new Set()
    let moduleConsts = new Map()
    function reportToken(node, token) {
      const start = nodeStartOffset(node)
      const key = `${start}:${token}`
      if (reported.has(key)) return
      reported.add(key)
      context.report({node, messageId: 'customClass', data: {token}})
    }
    function validateClassesModule(programNode) {
      for (const statement of programNode.body ?? []) {
        if (statement.type !== 'ExportNamedDeclaration') continue
        const declaration = statement.declaration
        if (!declaration || declaration.type !== 'VariableDeclaration') continue
        for (const declarator of declaration.declarations ?? []) {
          const init = declarator.init
          if (!init) continue
          const parts = []
          if (init.type === 'Literal') {
            if (typeof init.value === 'string') parts.push({node: init, value: init.value})
          } else if (
            init.type === 'TemplateLiteral' &&
            Array.isArray(init.expressions) &&
            init.expressions.length === 0
          ) {
            for (const quasi of init.quasis ?? []) {
              const cooked = quasi.value?.cooked
              if (typeof cooked === 'string') parts.push({node: quasi, value: cooked})
            }
          }
          for (const part of parts) {
            for (const token of part.value.split(/\s+/)) {
              if (isCustomClassToken(token)) reportToken(part.node, token)
            }
          }
        }
      }
    }
    function indexModuleConsts(programNode) {
      moduleConsts = new Map()
      for (const statement of programNode.body ?? []) {
        const declaration = statement.type === 'ExportNamedDeclaration' ? statement.declaration : statement
        if (!declaration || declaration.type !== 'VariableDeclaration') continue
        for (const declarator of declaration.declarations ?? []) {
          if (declarator.id && declarator.id.type === 'Identifier' && declarator.init) {
            moduleConsts.set(declarator.id.name, declarator.init)
          }
        }
      }
    }
    function collect(node, out, seen) {
      if (node === null || typeof node !== 'object') return
      switch (node.type) {
        case 'Identifier': {
          if (seen.has(node.name)) return
          const init = moduleConsts.get(node.name)
          if (!init) return
          seen.add(node.name)
          collect(init, out, seen)
          return
        }
        case 'MemberExpression': {
          if (
            node.object &&
            node.object.type === 'Identifier' &&
            node.computed === false &&
            node.property &&
            node.property.type === 'Identifier'
          ) {
            const init = moduleConsts.get(node.object.name)
            if (init && init.type === 'ObjectExpression') {
              for (const property of init.properties ?? []) {
                if (
                  property.type === 'Property' &&
                  property.computed === false &&
                  property.key &&
                  property.key.type === 'Identifier' &&
                  property.key.name === node.property.name
                ) {
                  collect(property.value, out, seen)
                }
              }
            }
          }
          return
        }
        case 'Literal':
          if (typeof node.value === 'string') out.push({node, value: node.value})
          return
        case 'TemplateLiteral':
          for (const quasi of node.quasis ?? []) {
            const cooked = quasi.value?.cooked
            if (typeof cooked === 'string') out.push({node: quasi, value: cooked})
          }
          for (const expression of node.expressions ?? []) collect(expression, out, seen)
          return
        case 'ConditionalExpression':
          collect(node.consequent, out, seen)
          collect(node.alternate, out, seen)
          return
        case 'LogicalExpression':
          collect(node.left, out, seen)
          collect(node.right, out, seen)
          return
        case 'BinaryExpression':
          collect(node.left, out, seen)
          collect(node.right, out, seen)
          return
        case 'CallExpression':
          for (const argument of node.arguments ?? []) collect(argument, out, seen)
          return
        case 'ArrayExpression':
          for (const element of node.elements ?? []) collect(element, out, seen)
          return
        case 'ObjectExpression':
          for (const property of node.properties ?? []) {
            if (property.type !== 'Property') continue
            const key = property.key
            if (key && key.type === 'Literal' && typeof key.value === 'string') out.push({node: key, value: key.value})
          }
          return
        default:
      }
    }
    return {
      Program(node) {
        const filename = context.filename ?? context.physicalFilename ?? ''
        inScope = isTailwindOnlyInScope(filename)
        reported = new Set()
        if (inScope) {
          indexModuleConsts(node)
          if (isClassesModuleFile(filename)) validateClassesModule(node)
        }
      },
      JSXAttribute(node) {
        if (!inScope) return
        const name = node.name
        if (!name || name.type !== 'JSXIdentifier' || name.name !== 'className') return
        const value = node.value
        if (!value) return
        const parts = []
        if (value.type === 'Literal') {
          if (typeof value.value === 'string') parts.push({node: value, value: value.value})
        } else if (value.type === 'JSXExpressionContainer') {
          collect(value.expression, parts, new Set())
        }
        for (const part of parts) {
          for (const token of part.value.split(/\s+/)) {
            if (isCustomClassToken(token)) reportToken(part.node, token)
          }
        }
      },
    }
  },
}

export {
  isApprovedReactHooksAllowlisted,
  toRepoRelativePath,
  APPROVED_REACT_HOOKS_ALLOWLIST,
  isRouterNativeUrlsInScope,
  isTailwindOnlyInScope,
  isCustomClassToken,
}

export default {
  meta: {name: 'napl'},
  rules: {
    'no-comments': noComments,
    'no-em-dash': noEmDash,
    'no-emoji': noEmoji,
    'approved-react-hooks': approvedReactHooks,
    'router-native-urls': routerNativeUrls,
    'tailwind-only-classnames': tailwindOnlyClassNames,
  },
}
