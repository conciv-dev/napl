import process from 'node:process'
import {afterEach, expect, test} from 'vitest'

import {resolveNaplBinary} from '../src/index.ts'

const original = process.env.NAPL_BIN

afterEach(() => {
  if (original === undefined) delete process.env.NAPL_BIN
  else process.env.NAPL_BIN = original
})

test('an explicit NAPL_BIN wins over every other candidate', () => {
  process.env.NAPL_BIN = '/somewhere/napl'
  expect(resolveNaplBinary(process.cwd())).toBe('/somewhere/napl')
})

test('without NAPL_BIN the checkout build is found from this package', () => {
  delete process.env.NAPL_BIN
  expect(resolveNaplBinary(process.cwd())).toMatch(/target\/(release|debug)\/napl$/)
})
