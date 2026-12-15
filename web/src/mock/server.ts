// The cardwatch API over the fake database, so the UI runs before the Rust server exists.
import type {
  Card,
  CategorySpend,
  Charges,
  FeeWaiver,
  Forecast,
  LimitUse,
  MerchantSpend,
  MonthlyReward,
  MonthlySpend,
  Overview,
  PendingList,
  Recurring,
  StatementDetail,
  StatementSummary,
  Txn,
  TxnPage,
} from '@/api/types'
import { addMonths, daysBetween, monthOf, monthRange } from '@/lib/dates'
import { nextDue, outstanding } from '@/lib/dues'
import { buildDb, type MockDb } from './fixtures'

export type MockMode = 'ok' | 'empty' | 'error' | 'slow'

class HttpError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message)
  }
}

const SPEND_KINDS = new Set<Txn['kind']>(['purchase', 'emi', 'fee', 'interest', 'tax'])
const CHARGE_KINDS = new Set<Txn['kind']>(['fee', 'interest', 'tax'])

/** Contract spend: debit purchases plus fees minus refunds; payments and cashback excluded. */
function spendOf(t: Txn): number {
  if (t.direction === 'debit' && SPEND_KINDS.has(t.kind)) return t.amount
  if (t.direction === 'credit' && t.kind === 'refund') return -t.amount
  return 0
}

/** `to` may be a month or a date; a month includes its last day. */
const inRange = (date: string, from?: string | null, to?: string | null) => (!from || date >= from) && (!to || date <= (to.length === 7 ? `${to}-31` : to))

function quantile(sorted: number[], q: number): number {
  if (sorted.length === 0) return 0
  const pos = (sorted.length - 1) * q
  const lo = Math.floor(pos)
  const hi = Math.ceil(pos)
  return Math.round(sorted[lo]! + (sorted[hi]! - sorted[lo]!) * (pos - lo))
}

export function createMockServer(db: MockDb) {
  const today = db.today
  const card = (id: string) => db.cards.find((c) => c.id === id)
  const label = (ids: string[]) => {
    const c = card(ids[0]!)
    return `${c?.product ?? ids[0]} ${ids.map((id) => `••${card(id)?.last4 ?? '----'}`).join(' ')}`
  }
  const latestFor = (cardId: string) =>
    db.statements.filter((s) => s.card_ids.includes(cardId)).sort((a, b) => b.statement_date.localeCompare(a.statement_date))[0] ?? null

  const pendingOn = (ids: string[]) => db.pending.filter((t) => t.card_id !== null && ids.includes(t.card_id))
  const sum = (rows: { amount: number }[]) => rows.reduce((n, t) => n + t.amount, 0)

  /** Used is the statement's total due, plus unbilled spend when the reading came from an alert email. */
  function limitOf(c: Card, latest: StatementSummary | null): LimitUse | null {
    const rule = db.limits[c.id]
    if (!c.active || !latest || !rule) return null
    const used = latest.total_due + (rule.source === 'alert' ? sum(pendingOn(latest.card_ids)) : 0)
    const as_of = rule.source === 'alert' ? today : latest.statement_date
    return { total: rule.total, available: rule.total - used, used, as_of, source: rule.source }
  }

  function feeWaiverOf(c: Card): FeeWaiver | null {
    const rule = db.fees[c.id]
    if (!c.active || !rule) return null
    const shift = (years: number) => `${Number(rule.yearStart.slice(0, 4)) + years}${rule.yearStart.slice(4)}`
    let n = Number(today.slice(0, 4)) - Number(rule.yearStart.slice(0, 4))
    if (shift(n) > today) n -= 1
    const [start, end] = [shift(n), shift(n + 1)]
    const inYear = (date: string) => date >= start && date < end
    const dated = new Map(db.statements.map((s) => [s.id, s.statement_date]))
    const billed = db.txns
      .filter((t) => t.card_id === c.id && inYear(dated.get(t.statement_id) ?? ''))
      .reduce((n, t) => n + (t.direction === 'debit' && t.kind === 'purchase' ? t.amount : t.direction === 'credit' && t.kind === 'refund' ? -t.amount : 0), 0)
    const unbilled = sum(pendingOn([c.id]).filter((t) => inYear(t.date)))
    return { fee: rule.fee, target: rule.target, billed, unbilled, year_start: start, renews_on: end, met: billed >= rule.target }
  }

  function overview(): Overview {
    const cards = db.cards.map((c) => {
      const rows = pendingOn([c.id])
      const latest = latestFor(c.id)
      return { card: c, latest, pending: { count: rows.length, amount: sum(rows) }, limit: limitOf(c, latest), fee_waiver: feeWaiverOf(c) }
    })
    const latest = cards.map((c) => c.latest)
    const unique = [...new Map(latest.filter((s) => s !== null).map((s) => [s.id, s])).values()]
    const upcoming = unique
      .filter((s) => s.paid_on === null && daysBetween(today, s.due_date) <= 30)
      .sort((a, b) => a.due_date.localeCompare(b.due_date))
      .map((s) => ({ date: s.due_date, statement_id: s.id, card_ids: s.card_ids, amount: s.total_due, due_state: s.due_state }))
    const alerts: Overview['alerts'] = []
    for (const s of unique) {
      const days = daysBetween(today, s.due_date)
      if (s.paid_on === null && days < 0) alerts.push({ level: 'fail', message: `${label(s.card_ids)} is overdue by ${-days} days.`, statement_id: s.id })
      else if (s.paid_on === null && days <= 5)
        alerts.push({
          level: 'warn',
          message: `${label(s.card_ids)} is due ${days === 0 ? 'today' : days === 1 ? 'tomorrow' : `in ${days} days`}.`,
          statement_id: s.id,
        })
      for (const check of s.checks)
        if (check.status !== 'pass') alerts.push({ level: check.status, message: `${label(s.card_ids)}: ${check.message}`, statement_id: s.id })
    }
    for (const s of db.statements) {
      if (unique.includes(s)) continue
      for (const check of s.checks)
        if (check.status === 'fail') alerts.push({ level: 'fail', message: `${label(s.card_ids)} (${s.statement_date}): ${check.message}`, statement_id: s.id })
    }
    return {
      total_outstanding: outstanding(latest),
      next_due: nextDue(latest),
      cards,
      upcoming,
      alerts,
      sync: { last_gmail_sync: db.lastSync, gmail_ok: true },
    }
  }

  function pending(cardId: string | null): PendingList {
    const rows = db.pending
      .filter((t) => !cardId || t.card_id === cardId)
      .sort((a, b) => b.date.localeCompare(a.date) || (b.time ?? '').localeCompare(a.time ?? ''))
    const byCard = new Map<string | null, PendingList['by_card'][number]>()
    for (const t of rows) {
      const entry = byCard.get(t.card_id) ?? {
        card_id: t.card_id,
        count: 0,
        amount: 0,
        since: t.card_id ? (latestFor(t.card_id)?.statement_date ?? null) : null,
      }
      entry.count += 1
      entry.amount += t.amount
      byCard.set(t.card_id, entry)
    }
    return { rows, total: rows.reduce((sum, t) => sum + t.amount, 0), by_card: [...byCard.values()], not_posted: cardId ? 0 : db.notPosted }
  }

  function spendMonthly(from: string, to: string): MonthlySpend[] {
    const sums = new Map<string, number>()
    for (const t of db.txns) {
      const month = monthOf(t.date)
      if (month < from || month > to) continue
      const key = `${month}|${t.card_id}`
      sums.set(key, (sums.get(key) ?? 0) + spendOf(t))
    }
    return [...sums].map(([key, spend]) => {
      const [month, card_id] = key.split('|') as [string, string]
      return { month, card_id, spend }
    })
  }

  function byCategory(month: string, cardId?: string | null) {
    const sums = new Map<string, number>()
    for (const t of db.txns) {
      if (monthOf(t.date) !== month || (cardId && t.card_id !== cardId)) continue
      const s = spendOf(t)
      if (s !== 0) sums.set(t.category, (sums.get(t.category) ?? 0) + s)
    }
    return sums
  }

  function categories(month: string, cardId?: string | null): CategorySpend[] {
    const now = byCategory(month, cardId)
    const prev = byCategory(addMonths(month, -1), cardId)
    const names = new Set([...now.keys(), ...prev.keys()])
    return [...names].map((category) => ({ category, spend: now.get(category) ?? 0, prev_month: prev.get(category) ?? 0 })).sort((a, b) => b.spend - a.spend)
  }

  function topMerchants(from: string | null, to: string | null, limit: number, cardId?: string | null): MerchantSpend[] {
    const sums = new Map<string, { spend: number; count: number }>()
    for (const t of db.txns) {
      if (!inRange(t.date, from, to) || (cardId && t.card_id !== cardId) || t.kind !== 'purchase' || t.direction !== 'debit') continue
      const m = sums.get(t.merchant) ?? { spend: 0, count: 0 }
      m.spend += t.amount
      m.count += 1
      sums.set(t.merchant, m)
    }
    return [...sums]
      .map(([merchant, v]) => ({ merchant, ...v }))
      .sort((a, b) => b.spend - a.spend)
      .slice(0, limit)
  }

  function recurring(): Recurring {
    const subscriptions = db.subscriptions.map((plan) => {
      const rows = db.txns.filter((t) => t.merchant === plan.merchant && t.card_id === plan.card_id).sort((a, b) => a.date.localeCompare(b.date))
      const last = rows[rows.length - 1]
      return {
        merchant: plan.merchant,
        card_id: plan.card_id,
        monthly: last?.amount ?? 0,
        last_charged: last?.date ?? today,
        months_seen: rows.length,
        price_history: rows.map((t) => ({ month: monthOf(t.date), amount: t.amount })),
      }
    })
    const emis = db.emis.map((e) => {
      const paidRows = db.txns.filter((t) => t.kind === 'emi' && t.card_id === e.card_id && t.description.startsWith(e.description)).length
      return { description: e.description, card_id: e.card_id, monthly: e.monthly, months_left: Math.max(0, e.tenure - paidRows) }
    })
    return { subscriptions, emis, annual_subscription_cost: subscriptions.reduce((s, x) => s + x.monthly * 12, 0) }
  }

  function forecast(): Forecast {
    const r = recurring()
    const subs = r.subscriptions.reduce((s, x) => s + x.monthly, 0)
    const emis = r.emis.filter((e) => (e.months_left ?? 1) > 0).reduce((s, e) => s + e.monthly, 0)
    const current = monthOf(today)
    const months = monthRange(addMonths(current, -12), addMonths(current, -1))
    const fixedMerchants = new Set(db.subscriptions.map((s) => s.merchant))
    const variable = months
      .map((m) => db.txns.filter((t) => monthOf(t.date) === m && t.kind !== 'emi' && !fixedMerchants.has(t.merchant)).reduce((s, t) => s + spendOf(t), 0))
      .filter((v) => v > 0)
      .sort((a, b) => a - b)
    const p25 = quantile(variable, 0.25)
    const median = quantile(variable, 0.5)
    const p75 = quantile(variable, 0.75)
    const fixed = subs + emis
    return {
      month: addMonths(current, 1),
      fixed: { subscriptions: subs, emis },
      variable: { p25, median, p75 },
      total: { low: fixed + p25, mid: fixed + median, high: fixed + p75 },
      months_of_history: variable.length,
    }
  }

  function charges(from: string | null, to: string | null): Charges {
    const rows = db.txns.filter((t) => CHARGE_KINDS.has(t.kind) && inRange(t.date, from, to)).sort((a, b) => b.date.localeCompare(a.date))
    const years = new Map<number, number>()
    for (const t of rows) years.set(Number(t.date.slice(0, 4)), (years.get(Number(t.date.slice(0, 4))) ?? 0) + t.amount)
    return { charges: rows, yearly: [...years].map(([year, total]) => ({ year, total })).sort((a, b) => a.year - b.year) }
  }

  function rewards(): MonthlyReward[] {
    const out: MonthlyReward[] = []
    for (const s of db.statements) {
      if (!s.rewards) continue
      const month = monthOf(s.statement_date)
      if (s.card_ids.length === 1) {
        const cardId = s.card_ids[0]!
        const earned = s.rewards.earned + s.rewards.bonus
        out.push({ month, card_id: cardId, earned, unit: s.rewards.unit, inr_value: earned * (db.rewardValue[cardId] ?? 0) })
        continue
      }
      for (const cardId of s.card_ids) {
        const earned = db.txns.filter((t) => t.statement_id === s.id && t.card_id === cardId).reduce((sum, t) => sum + (t.reward?.amount ?? 0), 0)
        out.push({ month, card_id: cardId, earned, unit: s.rewards.unit, inr_value: earned * (db.rewardValue[cardId] ?? 0) })
      }
    }
    return out.sort((a, b) => a.month.localeCompare(b.month))
  }

  function txns(p: URLSearchParams): TxnPage {
    const q = p.get('q')?.toLowerCase()
    const rows = db.txns
      .filter(
        (t) =>
          (!q || t.merchant.toLowerCase().includes(q) || t.description.toLowerCase().includes(q)) &&
          (!p.get('card') || t.card_id === p.get('card')) &&
          (!p.get('category') || t.category === p.get('category')) &&
          (!p.get('kind') || t.kind === p.get('kind')) &&
          inRange(t.date, p.get('from'), p.get('to')),
      )
      .sort((a, b) => b.date.localeCompare(a.date) || b.id - a.id)
    const size = Number(p.get('page_size') ?? 50)
    const page = Number(p.get('page') ?? 1)
    return { rows: rows.slice((page - 1) * size, page * size), total: rows.length }
  }

  function statementDetail(id: string): StatementDetail {
    const s = db.statements.find((x) => x.id === id)
    if (!s) throw new HttpError(404, 'not_found', 'No statement with that id.')
    return { ...s, txns: db.txns.filter((t) => t.statement_id === id) }
  }

  function markPaid(id: string, paidOn?: string) {
    const s = db.statements.find((x) => x.id === id)
    if (!s) throw new HttpError(404, 'not_found', 'No statement with that id.')
    s.paid_on = paidOn ?? today
    s.due_state = 'paid'
    return s
  }

  function setCategory(merchant: string, category: string) {
    if (!category.trim()) throw new HttpError(400, 'bad_request', 'Category is required.')
    let updated = 0
    for (const t of db.txns) {
      if (t.merchant !== merchant) continue
      t.category = category
      updated += 1
    }
    return { updated }
  }

  /** Answers one request, or throws HttpError. */
  function handle(method: string, url: URL, body: unknown, csrfHeader: string | null): unknown {
    const p = url.searchParams
    const path = url.pathname.replace(/^\/api/, '')
    if (method !== 'GET' && csrfHeader !== '1') throw new HttpError(403, 'forbidden', 'Missing X-Cardwatch header.')
    const parts = path.split('/').filter(Boolean)
    // The segment after /statements/ or /merchants/ is an id, except /merchants/top.
    const route = `${method} /${parts.map((x, i) => (i === 1 && ['statements', 'merchants'].includes(parts[0]!) && path !== '/merchants/top' ? ':id' : x)).join('/')}`
    switch (route) {
      case 'GET /overview':
        return overview()
      case 'GET /cards':
        return db.cards
      case 'GET /statements':
        return db.statements.filter((s) => (!p.get('card') || s.card_ids.includes(p.get('card')!)) && inRange(s.statement_date, p.get('from'), p.get('to')))
      case 'GET /statements/:id':
        return statementDetail(decodeURIComponent(parts[1]!))
      case 'GET /spend/monthly':
        return spendMonthly(p.get('from') ?? '0000-00', p.get('to') ?? '9999-99')
      case 'GET /spend/categories':
        return categories(p.get('month') ?? monthOf(today), p.get('card'))
      case 'GET /merchants/top':
        return topMerchants(p.get('from'), p.get('to'), Number(p.get('limit') ?? 10), p.get('card'))
      case 'GET /recurring':
        return recurring()
      case 'GET /forecast':
        return forecast()
      case 'GET /charges':
        return charges(p.get('from'), p.get('to'))
      case 'GET /rewards/monthly':
        return rewards()
      case 'GET /txns':
        return txns(p)
      case 'GET /pending':
        return pending(p.get('card'))
      case 'GET /health':
        return { ok: true, version: '0.0.0-mock', db_statements: db.statements.length, gmail_ok: true }
      case 'POST /statements/:id/paid':
        return markPaid(decodeURIComponent(parts[1]!), (body as { paid_on?: string } | null)?.paid_on)
      case 'PUT /merchants/:id/category':
        return setCategory(decodeURIComponent(parts[1]!), String((body as { category?: string } | null)?.category ?? ''))
      case 'POST /sync':
        db.lastSync = new Date().toISOString()
        return { new_statements: 0, new_alerts: 0, errors: [] }
      default:
        throw new HttpError(404, 'not_found', `No route for ${method} ${path}.`)
    }
  }

  return { handle, db }
}

export function emptyDb(today: string): MockDb {
  return {
    today,
    cards: [],
    statements: [],
    txns: [],
    subscriptions: [],
    emis: [],
    rewardValue: {},
    pending: [],
    notPosted: 0,
    lastSync: `${today}T06:00:00+05:30`,
    limits: {},
    fees: {},
  }
}

/** A `fetch` that answers `/api` from the mock and passes everything else through. */
export function createMockFetch(today: string, mode: () => MockMode, realFetch: typeof fetch) {
  const full = createMockServer(buildDb(today))
  const empty = createMockServer(emptyDb(today))
  return async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const url = new URL(typeof input === 'string' ? input : input instanceof URL ? input.href : input.url, location.origin)
    if (!url.pathname.startsWith('/api/')) return realFetch(input, init)
    const m = mode()
    await new Promise((r) => setTimeout(r, m === 'slow' ? 2500 : 120 + Math.random() * 180))
    const json = (status: number, data: unknown) => new Response(JSON.stringify(data), { status, headers: { 'content-type': 'application/json' } })
    if (m === 'error') return json(500, { error: { code: 'db_unavailable', message: 'The database could not be opened.' } })
    const method = (init?.method ?? 'GET').toUpperCase()
    const headers = new Headers(init?.headers)
    const body: unknown = typeof init?.body === 'string' ? JSON.parse(init.body) : null
    try {
      const data = (m === 'empty' ? empty : full).handle(method, url, body, headers.get('x-cardwatch'))
      return json(200, structuredClone(data))
    } catch (error) {
      if (error instanceof HttpError) return json(error.status, { error: { code: error.code, message: error.message } })
      throw error
    }
  }
}
