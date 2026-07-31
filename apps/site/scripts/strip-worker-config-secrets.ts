import {existsSync, readFileSync, writeFileSync} from 'node:fs'
import {resolve} from 'node:path'

const SECRET_VAR_NAMES = ['NAPL_SESSION_PASSWORD']

function stripSecretsFromWorkerConfig(configPath: string): void {
  if (!existsSync(configPath)) return
  const config = JSON.parse(readFileSync(configPath, 'utf8'))
  if (!config.vars) return
  for (const name of SECRET_VAR_NAMES) delete config.vars[name]
  writeFileSync(configPath, JSON.stringify(config))
}

stripSecretsFromWorkerConfig(resolve(import.meta.dirname, '../dist/server/wrangler.json'))
