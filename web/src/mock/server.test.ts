import { describe, expect, test } from 'vite-plus/test'
import type { Overview, PendingList } from '@/api/types'
import { outstanding } from '@/lib/dues'
import { buildDb } from './fixtures'
import { createMockServer } from './server'

const today = '2026-12-13'
const { handle } = createMockServer(buildDb(today))
const get = <T>(path: string) => handle('GET', new URL(path, 'http://127.0.0.1'), null, null) as T

describe('GET /api/pending', () => {
  test('lists every pending row newest first, with totals that add up', () => {
    const list = get<PendingList>('/api/pending')
    const keys = list.rows.map((t) => `${t.date} ${t.time ?? ''}`)
    expect(keys).toEqual([...keys].sort().reverse())
    expect(list.total).toBe(list.rows.reduce((s, t) => s + t.amount, 0))
    expect(list.by_card.reduce((s, c) => s + c.count, 0)).toBe(list.rows.length)
    expect(list.by_card.reduce((s, c) => s + c.amount, 0)).toBe(list.total)
  })

  test('by_card gives the latest statement date, or null for a card with none or an unknown card', () => {
    const list = get<PendingList>('/api/pending')
    const since = Object.fromEntries(list.by_card.map((c) => [c.card_id ?? 'unknown', c.since]))
    expect(since['hdfc-aurora']).toMatch(/^\d{4}-\d{2}-\d{2}$/)
    expect(since['hdfc-comet']).toBeNull()
    expect(since.unknown).toBeNull()
  })

  test('the card filter keeps only that card', () => {
    const list = get<PendingList>('/api/pending?card=hdfc-meadow')
    expect(list.rows.length).toBeGreaterThan(0)
    expect(list.rows.every((t) => t.card_id === 'hdfc-meadow')).toBe(true)
    expect(list.by_card.map((c) => c.card_id)).toEqual(['hdfc-meadow'])
  })
})

test('the overview counts pending per card and keeps it out of the outstanding total', () => {
  const overview = get<Overview>('/api/overview')
  const list = get<PendingList>('/api/pending')
  for (const { card, pending } of overview.cards) {
    const rows = list.rows.filter((t) => t.card_id === card.id)
    expect(pending).toEqual({ count: rows.length, amount: rows.reduce((s, t) => s + t.amount, 0) })
  }
  expect(overview.total_outstanding).toBe(outstanding(overview.cards.map((c) => c.latest)))
})

test('the overview gives each lane one limit reading and fee progress only for cards with a fee', () => {
  const { cards } = get<Overview>('/api/overview')
  const by = Object.fromEntries(cards.map((c) => [c.card.id, c]))
  expect(by['icici-voyager-3333']!.limit).toEqual(by['icici-voyager-4444']!.limit)
  expect(by['icici-voyager-3333']!.limit!.used).toBe(by['icici-voyager-3333']!.limit!.total - by['icici-voyager-3333']!.limit!.available)
  expect(by['hdfc-comet']!.limit).toBeNull()
  expect(by['axis-summit']!.limit).toBeNull()
  expect(by['hdfc-aurora']!.fee_waiver).toMatchObject({ year_start: '2026-04-15', renews_on: '2027-04-15', met: false })
  expect(by['hdfc-meadow']!.fee_waiver!.met).toBe(true)
  expect(by['icici-voyager-3333']!.fee_waiver).toBeNull()
})
