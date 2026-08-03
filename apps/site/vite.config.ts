import react from '@vitejs/plugin-react'
import {tanstackStart} from '@tanstack/react-start/plugin/vite'
import {cloudflare} from '@cloudflare/vite-plugin'
import {defineConfig, type Plugin} from 'vite'
import tailwindcss from '@tailwindcss/vite'
import mdx from 'fumadocs-mdx/vite'
import {seedDevSessionPassword} from './scripts/dev-session-password.ts'
import {naplReferencePlugin} from './vite-plugins/napl-reference-plugin.ts'

function dropWasmFromServerBundle(): Plugin {
  return {
    name: 'drop-wasm-from-server-bundle',
    generateBundle(_options, bundle) {
      if (this.environment.name !== 'ssr') return
      Object.keys(bundle)
        .filter((fileName) => fileName.endsWith('.wasm'))
        .forEach((fileName) => delete bundle[fileName])
    },
  }
}

const SHIKI_GRAMMAR = /[\\/]@shikijs[\\/]langs[\\/]dist[\\/](?!index\.)[^\\/]+\.mjs$/
const SHIKI_ONIGURUMA_WASM = /[\\/]@shikijs[\\/]engine-oniguruma[\\/]dist[\\/]wasm-inlined\.mjs$/

function dropShikiHighlighterFromServerBundle(): Plugin {
  return {
    name: 'drop-shiki-highlighter-from-server-bundle',
    apply: 'build',
    enforce: 'pre',
    load(id) {
      if (this.environment.name !== 'ssr') return null
      if (SHIKI_GRAMMAR.test(id)) return 'export default []\n'
      if (SHIKI_ONIGURUMA_WASM.test(id)) return 'export default new Uint8Array()\n'
      return null
    },
  }
}

export default defineConfig({
  server: {
    port: 3002,
  },
  plugins: [
    dropWasmFromServerBundle(),
    dropShikiHighlighterFromServerBundle(),
    cloudflare({
      viteEnvironment: {name: 'ssr'},
      config: (config) => ({
        vars: {...config.vars, NAPL_SESSION_PASSWORD: seedDevSessionPassword()},
      }),
    }),
    naplReferencePlugin(),
    mdx(),
    tailwindcss(),
    tanstackStart({
      prerender: {
        enabled: true,
      },
    }),
    react(),
  ],
  resolve: {
    tsconfigPaths: true,
  },
})
