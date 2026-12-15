// Dates are ISO `YYYY-MM-DD` and months `YYYY-MM`, always read as local calendar days.

const DAY = 86_400_000

export function parseDate(iso: string): Date {
  const [y, m, d] = iso.split('-').map(Number)
  return new Date(y!, (m ?? 1) - 1, d ?? 1)
}

export function toISODate(date: Date): string {
  const y = date.getFullYear()
  const m = String(date.getMonth() + 1).padStart(2, '0')
  const d = String(date.getDate()).padStart(2, '0')
  return `${y}-${m}-${d}`
}

export function todayISO(): string {
  return toISODate(new Date())
}

export function addDays(iso: string, days: number): string {
  const d = parseDate(iso)
  d.setDate(d.getDate() + days)
  return toISODate(d)
}

/** Whole calendar days from `from` to `to`; negative when `to` is earlier. */
export function daysBetween(from: string, to: string): number {
  return Math.round((parseDate(to).getTime() - parseDate(from).getTime()) / DAY)
}

/** The same day a month later, or the month's last day when it is shorter: 31 Jan gives 28 Feb. */
export function addOneMonth(iso: string): string {
  const d = parseDate(iso)
  const last = new Date(d.getFullYear(), d.getMonth() + 2, 0).getDate()
  return toISODate(new Date(d.getFullYear(), d.getMonth() + 1, Math.min(d.getDate(), last)))
}

export function monthOf(iso: string): string {
  return iso.slice(0, 7)
}

export function addMonths(month: string, n: number): string {
  const [y, m] = month.split('-').map(Number)
  const d = new Date(y!, m! - 1 + n, 1)
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`
}

/** Every month from `from` to `to`, inclusive. */
export function monthRange(from: string, to: string): string[] {
  const months: string[] = []
  for (let m = from; m <= to; m = addMonths(m, 1)) months.push(m)
  return months
}

// Fixed names: CLDR spells September "Sept" in en-IN and en-GB, but every other month has three letters.
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'] as const
const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'] as const
const monthName = (d: Date): string => MONTHS[d.getMonth()] ?? ''
const weekdayName = (d: Date): string => WEEKDAYS[d.getDay()] ?? ''
const monthLongFmt = new Intl.DateTimeFormat('en-GB', { month: 'long', year: 'numeric' })

/** Sat, 13 Dec */
export function formatDay(iso: string): string {
  const d = parseDate(iso)
  return `${weekdayName(d)}, ${d.getDate()} ${monthName(d)}`
}
/** 13 Dec */
export function formatDayMonth(iso: string): string {
  const d = parseDate(iso)
  return `${d.getDate()} ${monthName(d)}`
}
/** 13 Dec 2026 */
export function formatDate(iso: string): string {
  const d = parseDate(iso)
  return `${d.getDate()} ${monthName(d)} ${d.getFullYear()}`
}
/** Nov 2026 */
export function formatMonth(month: string): string {
  const d = parseDate(`${month}-01`)
  return `${monthName(d)} ${d.getFullYear()}`
}
/** November 2026 */
export const formatMonthLong = (month: string) => monthLongFmt.format(parseDate(`${month}-01`))
/** Nov, or Nov 25 when the month's year differs from `year`. */
export function formatMonthShort(month: string, year?: number): string {
  const d = parseDate(`${month}-01`)
  const short = monthName(d)
  return year === undefined || d.getFullYear() === year ? short : `${short} ${String(d.getFullYear()).slice(2)}`
}

/** "in 3 days", "today", "tomorrow", "3 days ago". */
export function relativeDays(days: number): string {
  if (days === 0) return 'today'
  if (days === 1) return 'tomorrow'
  if (days === -1) return 'yesterday'
  return days > 0 ? `in ${days} days` : `${-days} days ago`
}
