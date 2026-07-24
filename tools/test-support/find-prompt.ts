import {readFileSync, readdirSync} from 'node:fs'
import {join} from 'node:path'

export const findPromptFile = (dir: string, moduleName: string): string | null => {
  for (const entry of readdirSync(dir, {withFileTypes: true})) {
    if (entry.name === 'node_modules' || entry.name === 'target' || entry.name === '.napl') {
      continue
    }
    const full = join(dir, entry.name)
    if (entry.isDirectory()) {
      const nested = findPromptFile(full, moduleName)
      if (nested) {
        return nested
      }
      continue
    }
    if (entry.name.endsWith('.napl') || entry.name.endsWith('.🧑')) {
      if (new RegExp(`^module:\\s*${moduleName}\\s*$`, 'm').test(readFileSync(full, 'utf8'))) {
        return full
      }
    }
  }
  return null
}
