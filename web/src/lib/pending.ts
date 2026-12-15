import type { Paise } from '@/api/types'
import { formatDayMonth } from './dates'
import { formatINRWhole } from './money'

/**
 * A card's rough unbilled spend from bank alert emails: "₹2,543 unbilled since 10 Dec", or "₹1,240 unbilled"
 * before the first statement. Null when nothing is pending.
 */
export function pendingLine(pending: { count: number; amount: Paise }, since: string | null): string | null {
  if (pending.count === 0) return null
  const head = `${formatINRWhole(pending.amount)} unbilled`
  return since ? `${head} since ${formatDayMonth(since)}` : head
}
