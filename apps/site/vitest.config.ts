import {defineConfig} from 'vitest/config'

export default defineConfig({
  test: {
    globalSetup: ['./test/site-global-setup.ts'],
    projects: [
      './vitest.unit.config.ts',
      './vitest.validators.config.ts',
      './vitest.e2e.config.ts',
      './vitest.worker.config.ts',
    ],
  },
})
