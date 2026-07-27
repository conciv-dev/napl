import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    include: ['runner/**/*.test.ts', 'determinism/**/*.test.ts'],
    testTimeout: 30000,
  },
});
