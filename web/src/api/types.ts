// The cardwatch HTTP API, as .audit/cardwatch-api.md defines it.

/** Integer paise. ₹1 = 100. */
export type Paise = number
export type Status = 'pass' | 'warn' | 'fail'
export type DueState = 'paid' | 'upcoming' | 'due_soon' | 'due_tomorrow' | 'due_today' | 'overdue'
export type Bank = 'hdfc' | 'icici' | 'axis'
export type RewardUnit = 'inr_cashback' | 'points' | 'neucoins'
export type TxnKind = 'purchase' | 'payment' | 'refund' | 'cashback' | 'fee' | 'interest' | 'tax' | 'emi'

export interface Card {
  id: string
  bank: Bank
  product: string
  last4: string | null
  reward_unit: RewardUnit
  active: boolean
  /** Stable hex per card. */
  color: string
}

export interface CheckResult {
  id: string
  status: Status
  message: string
}

export interface StatementSummary {
  /** sha256 of the source PDF. */
  id: string
  bank: string
  product: string
  card_ids: string[]
  statement_date: string
  period_start: string
  period_end: string
  due_date: string
  total_due: Paise
  minimum_due: Paise
  previous_balance: Paise
  payments_and_credits: Paise
  purchases_and_debits: Paise
  finance_charges: Paise
  rewards: { earned: number; bonus: number; unit: string } | null
  checks: CheckResult[]
  worst: Status
  due_state: DueState
  paid_on: string | null
}

export interface Txn {
  id: number
  statement_id: string
  card_id: string
  date: string
  description: string
  /** Normalized. */
  merchant: string
  category: string
  amount: Paise
  direction: 'debit' | 'credit'
  kind: TxnKind
  reward: { amount: number; unit: string } | null
}

export interface StatementDetail extends StatementSummary {
  txns: Txn[]
}

/** How much of a card's credit limit is in use. Cards on one statement share one limit. */
export interface LimitUse {
  total: Paise
  available: Paise
  used: Paise
  /** The date of the reading `available` comes from. */
  as_of: string
  source: 'alert' | 'statement'
}

/** Progress toward a card's annual fee waiver in the current card year. */
export interface FeeWaiver {
  /** Before GST. */
  fee: Paise
  target: Paise
  /** Purchases minus refunds on statements dated in the card year. */
  billed: Paise
  /** Bank alert emails in the card year. Never part of `billed`. */
  unbilled: Paise
  year_start: string
  renews_on: string
  met: boolean
}

export interface Overview {
  total_outstanding: Paise
  next_due: { date: string; card_ids: string[]; amount: Paise } | null
  /** `pending` is never part of `total_outstanding` or any other figure here. */
  cards: Array<{
    card: Card
    latest: StatementSummary | null
    pending: { count: number; amount: Paise }
    limit: LimitUse | null
    fee_waiver: FeeWaiver | null
  }>
  upcoming: Array<{ date: string; statement_id: string; card_ids: string[]; amount: Paise; due_state: DueState }>
  alerts: Array<{ level: Status; message: string; statement_id?: string }>
  sync: { last_gmail_sync: string | null; gmail_ok: boolean }
}

export interface MonthlySpend {
  month: string
  card_id: string
  spend: Paise
}

export interface CategorySpend {
  category: string
  spend: Paise
  prev_month: Paise
}

export interface MerchantSpend {
  merchant: string
  spend: Paise
  count: number
}

export interface Subscription {
  merchant: string
  card_id: string
  monthly: Paise
  last_charged: string
  months_seen: number
  price_history: Array<{ month: string; amount: Paise }>
}

export interface Emi {
  description: string
  card_id: string
  monthly: Paise
  months_left: number | null
}

export interface Recurring {
  subscriptions: Subscription[]
  emis: Emi[]
  annual_subscription_cost: Paise
}

export interface Forecast {
  month: string
  fixed: { subscriptions: Paise; emis: Paise }
  variable: { p25: Paise; median: Paise; p75: Paise }
  total: { low: Paise; mid: Paise; high: Paise }
  months_of_history: number
}

/** The contract writes this as "Array<Txn> plus { yearly }"; the UI reads it as one object. */
export interface Charges {
  charges: Txn[]
  yearly: Array<{ year: number; total: Paise }>
}

export interface MonthlyReward {
  month: string
  card_id: string
  earned: number
  unit: string
  inr_value: Paise
}

export interface TxnPage {
  rows: Txn[]
  total: number
}

export interface TxnFilters {
  q?: string
  card?: string
  category?: string
  kind?: TxnKind
  from?: string
  to?: string
  page?: number
  page_size?: number
}

/** A card transaction from a bank alert email that no statement covers yet. Never part of any total. */
export interface PendingTxn {
  /** Gmail message id. */
  id: string
  /** Null when no card in the registry has this bank and last4. */
  card_id: string | null
  bank: Bank
  card_last4: string
  date: string
  /** HH:MM:SS, when the email gives one. */
  time: string | null
  /** As the email gives it; a UPI alert may only have a masked payee VPA. */
  merchant: string
  amount: Paise
  channel: 'card' | 'upi'
}

export interface PendingList {
  /** Newest first. */
  rows: PendingTxn[]
  total: Paise
  by_card: Array<{ card_id: string | null; count: number; amount: Paise; /** Latest statement date, null when none. */ since: string | null }>
  /** Alerts no statement row matched although a statement covers their date: declined or reversed. Hidden. */
  not_posted: number
}

export interface SyncResult {
  new_statements: number
  new_alerts: number
  errors: string[]
}

export interface Health {
  ok: boolean
  version: string
  db_statements: number
  gmail_ok: boolean
}

export interface ApiErrorBody {
  error: { code: string; message: string }
}
