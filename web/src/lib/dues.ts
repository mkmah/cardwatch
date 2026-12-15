import type { DueState, Overview, Paise, StatementSummary } from '@/api/types'
import { daysBetween } from './dates'

/**
 * What is still owed across statements. A statement that covers two cards (ICICI) appears once per
 * card, so it is keyed by id and counted once.
 */
export function outstanding(statements: Iterable<StatementSummary | null | undefined>): Paise {
  const unpaid = new Map<string, Paise>()
  for (const s of statements) if (s && s.due_state !== 'paid') unpaid.set(s.id, s.total_due)
  let total = 0
  for (const amount of unpaid.values()) total += amount
  return total
}

/** The earliest unpaid due date and what falls on it, counting each statement once. */
export function nextDue(statements: Iterable<StatementSummary | null | undefined>): Overview['next_due'] {
  const byId = new Map<string, StatementSummary>()
  for (const s of statements) if (s && s.due_state !== 'paid') byId.set(s.id, s)
  const unpaid = [...byId.values()].sort((a, b) => a.due_date.localeCompare(b.due_date))
  const first = unpaid[0]
  if (!first) return null
  const same = unpaid.filter((s) => s.due_date === first.due_date)
  return { date: first.due_date, card_ids: same.flatMap((s) => s.card_ids), amount: same.reduce((sum, s) => sum + s.total_due, 0) }
}

export function dueState(due: string, paidOn: string | null, today: string): DueState {
  if (paidOn) return 'paid'
  const days = daysBetween(today, due)
  if (days < 0) return 'overdue'
  if (days === 0) return 'due_today'
  if (days === 1) return 'due_tomorrow'
  if (days <= 5) return 'due_soon'
  return 'upcoming'
}

export const dueLabel: Record<DueState, string> = {
  paid: 'Paid',
  upcoming: 'Upcoming',
  due_soon: 'Due soon',
  due_tomorrow: 'Due tomorrow',
  due_today: 'Due today',
  overdue: 'Overdue',
}

/**
 * Marks one statement paid inside an overview. Its amount leaves the total once, even when two
 * card tiles show it.
 */
export function withPaid(overview: Overview, statementId: string, paidOn: string): Overview {
  const target = overview.cards.find((c) => c.latest?.id === statementId)?.latest
  if (!target || target.paid_on !== null) return overview
  const cards = overview.cards.map((entry) =>
    entry.latest?.id === statementId ? { ...entry, latest: { ...entry.latest, paid_on: paidOn, due_state: 'paid' as const } } : entry,
  )
  return {
    ...overview,
    cards,
    total_outstanding: overview.total_outstanding - target.total_due,
    next_due: nextDue(cards.map((c) => c.latest)),
    upcoming: overview.upcoming.filter((u) => u.statement_id !== statementId),
  }
}
