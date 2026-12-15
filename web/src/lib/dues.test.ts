import { describe, expect, test } from 'vite-plus/test'
import type { Overview, StatementSummary } from '@/api/types'
import { dueState, nextDue, outstanding, withPaid } from './dues'

function statement(id: string, cardIds: string[], totalDue: number, dueDate: string, paidOn: string | null = null): StatementSummary {
  return {
    id,
    bank: 'icici',
    product: 'Voyager',
    card_ids: cardIds,
    statement_date: '2026-12-01',
    period_start: '2026-11-02',
    period_end: '2026-12-01',
    due_date: dueDate,
    total_due: totalDue,
    minimum_due: 20000,
    previous_balance: 0,
    payments_and_credits: 0,
    purchases_and_debits: totalDue,
    finance_charges: 0,
    rewards: null,
    checks: [],
    worst: 'pass',
    due_state: paidOn ? 'paid' : 'upcoming',
    paid_on: paidOn,
  }
}

const icici = statement('icici-dec', ['icici-voyager-3333', 'icici-voyager-4444'], 1060399, '2026-12-21')
const aurora = statement('aurora-dec', ['hdfc-aurora'], 2351252, '2026-12-29')
const harbor = statement('harbor-nov', ['axis-harbor'], 2309572, '2026-03-01', '2026-12-02')

describe('statement counts once', () => {
  test('a statement listed under both of its cards adds its total once', () => {
    // The overview lists ICICI's one statement under each of its two cards.
    expect(outstanding([icici, icici, aurora])).toBe(1060399 + 2351252)
  })

  test('paid statements and cards with no statement add nothing', () => {
    expect(outstanding([icici, icici, harbor, null])).toBe(1060399)
  })

  test('the next due date counts a shared statement once and names both cards', () => {
    expect(nextDue([icici, aurora, icici])).toEqual({
      date: '2026-12-21',
      card_ids: ['icici-voyager-3333', 'icici-voyager-4444'],
      amount: 1060399,
    })
  })

  test('marking a shared statement paid takes its amount off the total once', () => {
    const overview: Overview = {
      total_outstanding: outstanding([icici, icici, aurora]),
      next_due: nextDue([icici, icici, aurora]),
      cards: [
        {
          card: {
            id: 'icici-voyager-3333',
            bank: 'icici',
            product: 'Voyager',
            last4: '3333',
            reward_unit: 'points',
            active: true,
            color: '#e5484d',
          },
          latest: icici,
          pending: { count: 0, amount: 0 },
          limit: null,
          fee_waiver: null,
        },
        {
          card: {
            id: 'icici-voyager-4444',
            bank: 'icici',
            product: 'Voyager',
            last4: '4444',
            reward_unit: 'points',
            active: true,
            color: '#d6409f',
          },
          latest: icici,
          pending: { count: 0, amount: 0 },
          limit: null,
          fee_waiver: null,
        },
        {
          card: {
            id: 'hdfc-aurora',
            bank: 'hdfc',
            product: 'Aurora',
            last4: '1111',
            reward_unit: 'points',
            active: true,
            color: '#4f6bed',
          },
          latest: aurora,
          pending: { count: 2, amount: 254300 },
          limit: null,
          fee_waiver: null,
        },
      ],
      upcoming: [
        {
          date: icici.due_date,
          statement_id: icici.id,
          card_ids: icici.card_ids,
          amount: icici.total_due,
          due_state: 'upcoming',
        },
      ],
      alerts: [],
      sync: { last_gmail_sync: null, gmail_ok: true },
    }
    const after = withPaid(overview, 'icici-dec', '2026-12-12')
    expect(after.total_outstanding).toBe(2351252)
    expect(after.cards.filter((c) => c.latest?.paid_on === '2026-12-12')).toHaveLength(2)
    expect(after.next_due?.date).toBe('2026-12-29')
    expect(after.upcoming).toEqual([])
    expect(withPaid(after, 'icici-dec', '2026-12-13')).toBe(after)
  })
})

test('dueState follows the reminder windows', () => {
  expect(dueState('2026-12-12', null, '2026-12-12')).toBe('due_today')
  expect(dueState('2026-12-13', null, '2026-12-12')).toBe('due_tomorrow')
  expect(dueState('2026-12-17', null, '2026-12-12')).toBe('due_soon')
  expect(dueState('2026-12-18', null, '2026-12-12')).toBe('upcoming')
  expect(dueState('2026-12-11', null, '2026-12-12')).toBe('overdue')
  expect(dueState('2026-12-11', '2026-12-10', '2026-12-12')).toBe('paid')
})
