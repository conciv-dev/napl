import {defineConfig} from 'vitest/config'

export default defineConfig({
  test: {
    name: 'validators',
    environment: 'node',
    include: ['test/validators/**/*.test.ts'],
    testTimeout: 180_000,
    hookTimeout: 180_000,
    fileParallelism: false,
    pool: 'forks',
  },
})
