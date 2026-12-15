import { expect, test } from 'vite-plus/test'
import { pendingLine } from './pending'

test('nothing pending shows no line', () => {
  expect(pendingLine({ count: 0, amount: 0 }, '2026-12-10')).toBeNull()
})

test('unbilled since the latest statement, in whole rupees', () => {
  expect(pendingLine({ count: 2, amount: 254350 }, '2026-12-10')).toBe('₹2,544 unbilled since 10 Dec')
})

test('a card with no statement yet shows only the amount', () => {
  expect(pendingLine({ count: 1, amount: 135000 }, null)).toBe('₹1,350 unbilled')
})
