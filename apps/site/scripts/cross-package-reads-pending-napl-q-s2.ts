import {dirname, join, resolve} from 'node:path'
import {fileURLToPath} from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))

export const SCHEDULED_FOR_REPLACEMENT_BY_NAPL_Q_IN_PHASE_S2 = true

export const siteRoot = resolve(here, '..')

const repoRootOutsideThisPackage = resolve(here, '../../..')

export interface CrossPackageFixtureSource {
  collection: 'source' | 'example'
  promptRoot: string
  projectRoot: string
  stateDir: string
}

export const crossPackageFixtureSources: CrossPackageFixtureSource[] = [
  {
    collection: 'source',
    promptRoot: join(repoRootOutsideThisPackage, 'src'),
    projectRoot: join(repoRootOutsideThisPackage, 'src'),
    stateDir: join(repoRootOutsideThisPackage, 'src/.napl'),
  },
  {
    collection: 'example',
    promptRoot: join(repoRootOutsideThisPackage, 'examples'),
    projectRoot: repoRootOutsideThisPackage,
    stateDir: join(repoRootOutsideThisPackage, '.napl'),
  },
]
