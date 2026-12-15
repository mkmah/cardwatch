import { describe, expect, it } from 'vite-plus/test'
import { addOneMonth, formatDate, formatDay, formatDayMonth, formatMonth, formatMonthShort } from './dates'

describe('date labels', () => {
  it('spells every month with three letters, September included', () => {
    expect(formatMonthShort('2026-09')).toBe('Sep')
    expect(formatMonth('2026-09')).toBe('Sep 2026')
    expect(formatDate('2026-09-05')).toBe('5 Sep 2026')
    expect(formatDay('2026-12-13')).toBe('Sun, 13 Dec')
    expect(formatDayMonth('2026-12-13')).toBe('13 Dec')
  })

  it('adds the year only when it differs', () => {
    expect(formatMonthShort('2025-12', 2026)).toBe('Dec 25')
    expect(formatMonthShort('2026-01', 2026)).toBe('Jan')
  })
})

describe('addOneMonth', () => {
  it('keeps the day of the month', () => {
    expect(addOneMonth('2026-11-23')).toBe('2026-12-23')
    expect(addOneMonth('2026-12-10')).toBe('2027-01-10')
  })

  it('stops at the end of a shorter month', () => {
    expect(addOneMonth('2027-01-31')).toBe('2027-02-28')
  })
})
