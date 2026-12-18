import { expect, it } from 'vitest'
import { append, validRules } from '../src/rules'

it('accepts quoted local paths, rejects duplicates and arguments', () => {
  const entries = append([], '"C:\\Games\\Racer.exe"')
  expect(entries).toEqual(['C:\\Games\\Racer.exe'])
  expect(() => append(entries, 'c:\\games\\racer.exe')).toThrow()
  expect(() => append(entries, 'C:\\Racer.exe -test')).toThrow()
  expect(() => append(entries, 'racer.exe')).toThrow()
})
it('validates status and flags', () => {
  const settings = { enabled: false, paths: [], startup: false, isolated: true, owned: false, held: false, warning: null }
  expect(validRules(settings)).toBe(true)
  expect(validRules({ ...settings, held: 'no' })).toBe(false)
})
