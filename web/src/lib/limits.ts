import type { FeeWaiver, LimitUse, Status } from '@/api/types'
import { formatDayMonth } from './dates'
import { formatINRWhole } from './money'

/** "₹50,123 of ₹2,00,000 used". */
export function limitLine(l: LimitUse): string {
  return `${formatINRWhole(l.used)} of ${formatINRWhole(l.total)} used`
}

/** The share of the limit in use, from 0 to 1. */
export function usedShare(l: LimitUse): number {
  return l.total > 0 ? Math.min(1, Math.max(0, l.used / l.total)) : 0
}

/** Neutral under 30 %, a warning up to 70 %, a failure above. */
export function limitTone(share: number): Status | null {
  if (share > 0.7) return 'fail'
  if (share >= 0.3) return 'warn'
  return null
}

/** Where the available amount comes from: "From an alert email on 13 Dec" or "From the 10 Dec statement". */
export function limitAsOf(l: LimitUse): string {
  return l.source === 'alert' ? `From an alert email on ${formatDayMonth(l.as_of)}` : `From the ${formatDayMonth(l.as_of)} statement`
}

/** "Fee waiver ₹1,42,000 of ₹4,00,000, renews 24 May", or "Next year's fee waived" once the target is met. */
export function feeLine(f: FeeWaiver): string {
  if (f.met) return "Next year's fee waived"
  return `Fee waiver ${formatINRWhole(f.billed)} of ${formatINRWhole(f.target)}, renews ${formatDayMonth(f.renews_on)}`
}

/** "+ ₹8,000 unbilled" while the target is not met, else null. */
export function feeUnbilled(f: FeeWaiver): string | null {
  return !f.met && f.unbilled > 0 ? `+ ${formatINRWhole(f.unbilled)} unbilled` : null
}
