import { expect, test } from 'vite-plus/test'
import type { FeeWaiver, LimitUse } from '@/api/types'
import { feeLine, feeUnbilled, limitAsOf, limitLine, limitTone, usedShare } from './limits'

const limit: LimitUse = { total: 20000000, available: 14987655, used: 5012345, as_of: '2026-12-10', source: 'statement' }

test('the limit line gives used and total in whole rupees', () => {
  expect(limitLine(limit)).toBe('₹50,123 of ₹2,00,000 used')
})

test('the meter is neutral under 30 %, amber to 70 %, red above', () => {
  expect(usedShare(limit)).toBeCloseTo(0.251, 3)
  expect(limitTone(0.29)).toBeNull()
  expect(limitTone(0.3)).toBe('warn')
  expect(limitTone(0.7)).toBe('warn')
  expect(limitTone(0.71)).toBe('fail')
  expect(usedShare({ ...limit, used: -100 })).toBe(0)
  expect(usedShare({ ...limit, total: 0 })).toBe(0)
})

test('the reading says where it came from', () => {
  expect(limitAsOf(limit)).toBe('From the 10 Dec statement')
  expect(limitAsOf({ ...limit, source: 'alert', as_of: '2026-12-13' })).toBe('From an alert email on 13 Dec')
})

const fee: FeeWaiver = {
  fee: 250000,
  target: 40000000,
  billed: 14200000,
  unbilled: 800000,
  year_start: '2026-04-15',
  renews_on: '2027-04-15',
  met: false,
}

test('fee progress names the target and the renewal date, with unbilled apart', () => {
  expect(feeLine(fee)).toBe('Fee waiver ₹1,42,000 of ₹4,00,000, renews 15 Apr')
  expect(feeUnbilled(fee)).toBe('+ ₹8,000 unbilled')
  expect(feeUnbilled({ ...fee, unbilled: 0 })).toBeNull()
})

test('a met target says next year is waived', () => {
  const met = { ...fee, billed: 40000000, met: true }
  expect(feeLine(met)).toBe("Next year's fee waived")
  expect(feeUnbilled(met)).toBeNull()
})
