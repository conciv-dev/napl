import {defineConfig} from 'vitest/config'

export default defineConfig({
  test: {
    name: 'worker',
    environment: 'node',
    include: ['test/worker/**/*.it.test.ts'],
    testTimeout: 180_000,
    hookTimeout: 180_000,
    fileParallelism: false,
    pool: 'forks',
  },
})
