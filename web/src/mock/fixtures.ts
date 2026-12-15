// Fake data for the dev mock. Every merchant amount, date and balance here is generated from a
// seed; none of it comes from a real statement.
import type { Card, CheckResult, Paise, PendingTxn, RewardUnit, StatementSummary, Status, Txn } from '@/api/types'
import { addDays, addMonths, monthOf, parseDate, toISODate } from '@/lib/dates'
import { dueState } from '@/lib/dues'

export interface SubscriptionPlan {
  merchant: string
  card_id: string
  category: string
  day: number
  /** Rupees per month, newest last. A change happens `changedMonthsAgo` months back. */
  prices: [number] | [number, number]
  changedMonthsAgo?: number
}

export interface EmiPlan {
  description: string
  card_id: string
  monthly: Paise
  startMonthsAgo: number
  tenure: number
}

export interface MockDb {
  today: string
  cards: Card[]
  statements: StatementSummary[]
  txns: Txn[]
  subscriptions: SubscriptionPlan[]
  emis: EmiPlan[]
  /** ₹ value of one reward unit, in paise, per card. */
  rewardValue: Record<string, number>
  /** Alerts the server's reconcile left pending. The mock skips reconcile and serves these as they are. */
  pending: PendingTxn[]
  notPosted: number
  lastSync: string
  /** Each card's credit limit, and whether the newest reading came from an alert email. Cards on one statement share one. */
  limits: Record<string, { total: Paise; source: 'alert' | 'statement' }>
  /** Annual fee rules, as cards.toml's `[card.fee]` gives them. */
  fees: Record<string, { fee: Paise; target: Paise; yearStart: string }>
}

export const CARDS: Card[] = [
  { id: 'hdfc-aurora', bank: 'hdfc', product: 'Aurora', last4: '1111', reward_unit: 'points', active: true, color: '#4f6bed' },
  { id: 'hdfc-meadow', bank: 'hdfc', product: 'Meadow', last4: '2222', reward_unit: 'neucoins', active: true, color: '#9b5de5' },
  { id: 'hdfc-comet', bank: 'hdfc', product: 'Comet', last4: '8888', reward_unit: 'inr_cashback', active: true, color: '#f08a24' },
  { id: 'icici-voyager-3333', bank: 'icici', product: 'Voyager', last4: '3333', reward_unit: 'points', active: true, color: '#e5484d' },
  { id: 'icici-voyager-4444', bank: 'icici', product: 'Voyager', last4: '4444', reward_unit: 'points', active: true, color: '#d6409f' },
  { id: 'axis-harbor', bank: 'axis', product: 'Harbor', last4: '5555', reward_unit: 'inr_cashback', active: true, color: '#12a594' },
  { id: 'axis-summit', bank: 'axis', product: 'Summit', last4: '6666', reward_unit: 'points', active: false, color: '#8b8d98' },
]

type Range = readonly [min: number, max: number]
interface Shop {
  merchant: string
  category: string
  rupees: Range
  /** Expected visits per month. */
  rate: number
  description: string
}

const shop = (merchant: string, category: string, rupees: Range, rate: number, description = merchant.toUpperCase()): Shop => ({
  merchant,
  category,
  rupees,
  rate,
  description,
})

const everyday = [
  shop('Swiggy', 'Dining', [240, 1150], 4, 'SWIGGY BANGALORE'),
  shop('Zomato', 'Dining', [260, 1400], 2.5, 'ZOMATO ONLINE ORDER'),
  shop('Blinkit', 'Groceries', [120, 1100], 3, 'BLINKIT GURGAON'),
  shop('Zepto', 'Groceries', [150, 900], 2, 'ZEPTO MARKETPLACE'),
  shop('Uber', 'Transport', [140, 720], 4, 'UBER INDIA SYSTEMS'),
  shop('Amazon', 'Shopping', [300, 6200], 2, 'AMAZON PAY INDIA'),
  shop('Apollo Pharmacy', 'Health', [180, 2400], 0.7),
  shop('Third Wave Coffee', 'Dining', [190, 640], 1.5, 'THIRD WAVE COFFEE ROASTERS'),
]

const PROFILES: Record<string, Shop[]> = {
  aurora: [
    ...everyday,
    shop('IndiGo', 'Travel', [3800, 14500], 0.5, 'INDIGO AIRLINES WEB'),
    shop('Marriott', 'Travel', [6500, 21000], 0.25, 'COURTYARD MARRIOTT'),
    shop('Social', 'Dining', [1400, 4800], 1, 'SOCIAL KORAMANGALA'),
    shop('Indian Oil', 'Fuel', [1500, 3400], 1.2, 'INDIAN OIL FUEL STATION'),
    shop('BookMyShow', 'Entertainment', [420, 1800], 0.8, 'BOOKMYSHOW MUMBAI'),
  ],
  meadow: [
    shop('BigBasket', 'Groceries', [600, 3800], 3, 'BIGBASKET BANGALORE'),
    shop('Croma', 'Electronics', [1800, 28000], 0.3, 'CROMA RETAIL'),
    shop('Nykaa', 'Shopping', [700, 5200], 0.8, 'NYKAA ONLINE'),
    shop('Westside', 'Shopping', [900, 4200], 0.6, 'WESTSIDE TRENT'),
    shop('Airtel', 'Utilities', [599, 1199], 1, 'AIRTEL POSTPAID'),
    shop('BESCOM', 'Utilities', [900, 3200], 1, 'BESCOM ELECTRICITY BILL'),
  ],
  voyager3333: [
    shop('Yatra', 'Travel', [2800, 22000], 0.6, 'YATRA ONLINE LTD'),
    shop('IRCTC', 'Travel', [420, 2600], 0.8, 'IRCTC E-TICKETING'),
    shop('Ola', 'Transport', [120, 640], 2, 'OLA CABS'),
    shop('DMart', 'Groceries', [800, 4100], 1.5, 'AVENUE SUPERMARTS DMART'),
    shop('HP Petrol', 'Fuel', [1500, 3000], 1, 'HPCL FUEL'),
  ],
  voyager4444: [
    shop('Myntra', 'Shopping', [700, 4600], 0.9, 'MYNTRA DESIGNS'),
    shop('Uber', 'Transport', [140, 720], 2.5, 'UBER INDIA SYSTEMS'),
    shop('Cult.fit', 'Health', [1500, 2600], 0.4, 'CULTFIT CUREFIT'),
    shop('Zomato', 'Dining', [260, 1400], 1.5, 'ZOMATO ONLINE ORDER'),
  ],
  harbor: [
    shop('Meesho', 'Shopping', [400, 9000], 2.5, 'MEESHO ONLINE'),
    shop('Swiggy', 'Dining', [240, 1150], 3, 'SWIGGY BANGALORE'),
    shop('Uber', 'Transport', [140, 720], 2, 'UBER INDIA SYSTEMS'),
    shop('Cleartrip', 'Travel', [2200, 9500], 0.3, 'CLEARTRIP PVT LTD'),
    shop('Jio', 'Utilities', [299, 999], 1, 'RELIANCE JIO RECHARGE'),
    shop('PVR', 'Entertainment', [450, 1600], 0.6, 'PVR INOX'),
  ],
  summit: [...everyday.slice(0, 6), shop('Taj Hotels', 'Travel', [5200, 18000], 0.2, 'TAJ HOTELS IHCL')],
}

export const SUBSCRIPTIONS: SubscriptionPlan[] = [
  { merchant: 'Netflix', card_id: 'hdfc-aurora', category: 'Entertainment', day: 6, prices: [649, 799], changedMonthsAgo: 4 },
  { merchant: 'Google One', card_id: 'hdfc-aurora', category: 'Software', day: 14, prices: [130] },
  { merchant: 'Apple iCloud', card_id: 'hdfc-meadow', category: 'Software', day: 2, prices: [75] },
  { merchant: 'Spotify', card_id: 'icici-voyager-4444', category: 'Entertainment', day: 21, prices: [119] },
  { merchant: 'YouTube Premium', card_id: 'axis-harbor', category: 'Entertainment', day: 11, prices: [149] },
]

export const EMIS: EmiPlan[] = [
  { description: 'EMI Apple iPhone 16', card_id: 'hdfc-aurora', monthly: 665825, startMonthsAgo: 8, tenure: 12 },
  { description: 'EMI Samsung 55" TV', card_id: 'axis-harbor', monthly: 482300, startMonthsAgo: 3, tenure: 9 },
]

interface Group {
  key: keyof typeof PROFILES
  bank: Card['bank']
  product: string
  cardIds: string[]
  /** Days since the latest statement. */
  lag: number
  /** Statements to generate. */
  count: number
  /** For a closed card: months between its last statement and now. */
  closedMonthsAgo?: number
  unit: RewardUnit
  dueAfter: number
}

const GROUPS: Group[] = [
  { key: 'aurora', bank: 'hdfc', product: 'Aurora', cardIds: ['hdfc-aurora'], lag: 3, count: 18, unit: 'points', dueAfter: 20 },
  { key: 'meadow', bank: 'hdfc', product: 'Meadow', cardIds: ['hdfc-meadow'], lag: 18, count: 18, unit: 'neucoins', dueAfter: 20 },
  {
    key: 'voyager3333',
    bank: 'icici',
    product: 'Voyager',
    cardIds: ['icici-voyager-3333', 'icici-voyager-4444'],
    lag: 11,
    count: 18,
    unit: 'points',
    dueAfter: 20,
  },
  { key: 'harbor', bank: 'axis', product: 'Harbor', cardIds: ['axis-harbor'], lag: 25, count: 18, unit: 'inr_cashback', dueAfter: 20 },
  { key: 'summit', bank: 'axis', product: 'Summit', cardIds: ['axis-summit'], lag: 7, count: 11, closedMonthsAgo: 6, unit: 'points', dueAfter: 18 },
]

const LIMITS: MockDb['limits'] = {
  'hdfc-aurora': { total: 40000000, source: 'statement' },
  'hdfc-meadow': { total: 25000000, source: 'statement' },
  'icici-voyager-3333': { total: 25000000, source: 'alert' },
  'icici-voyager-4444': { total: 25000000, source: 'alert' },
  'axis-harbor': { total: 12000000, source: 'alert' },
}

/** Made-up fee rules. Meadow's low target shows a waiver already earned. */
const FEES: MockDb['fees'] = {
  'hdfc-aurora': { fee: 200000, target: 50000000, yearStart: '2026-04-15' },
  'hdfc-meadow': { fee: 120000, target: 5000000, yearStart: '2026-08-10' },
  'hdfc-comet': { fee: 75000, target: 15000000, yearStart: '2026-03-01' },
  'axis-harbor': { fee: 60000, target: 32000000, yearStart: '2026-06-20' },
}

const REWARD_VALUE: Record<string, number> = {
  'hdfc-aurora': 40,
  'hdfc-meadow': 75,
  'hdfc-comet': 100,
  'icici-voyager-3333': 30,
  'icici-voyager-4444': 30,
  'axis-harbor': 100,
  'axis-summit': 15,
}

function mulberry32(seed: number) {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = a
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

const round100 = (paise: number) => Math.round(paise / 100) * 100

/** Builds the whole fake database for a given "today". The same date always gives the same data. */
export function buildDb(today: string, seed = 7733): MockDb {
  const rand = mulberry32(seed)
  const between = (min: number, max: number) => min + rand() * (max - min)
  const int = (min: number, max: number) => Math.floor(between(min, max + 1))
  const amountIn = ([min, max]: Range): Paise => {
    const rupees = between(min, max)
    return rand() < 0.35 ? Math.round(rupees) * 100 : Math.round(rupees * 100)
  }
  const sha = () => Array.from({ length: 64 }, () => '0123456789abcdef'[int(0, 15)]).join('')
  const poisson = (lambda: number) => {
    let k = 0
    let p = Math.exp(-lambda)
    let s = p
    const u = rand()
    while (u > s) {
      k += 1
      p *= lambda / k
      s += p
    }
    return k
  }

  const statements: StatementSummary[] = []
  const txns: Txn[] = []
  let nextId = 1000
  const currentMonth = monthOf(today)

  for (const group of GROUPS) {
    const latest = group.closedMonthsAgo ? addMonthsToDate(addDays(today, -group.lag), -group.closedMonthsAgo) : addDays(today, -group.lag)
    let previousTotal: Paise = round100(between(8000, 22000) * 100)
    for (let i = group.count - 1; i >= 0; i -= 1) {
      const statementDate = addMonthsToDate(latest, -i)
      const periodStart = addDays(addMonthsToDate(statementDate, -1), 1)
      const dueDate = addDays(statementDate, group.dueAfter)
      const monthsAgo = monthDiff(monthOf(statementDate), currentMonth)
      const id = sha()
      const rows: Txn[] = []
      const push = (t: Omit<Txn, 'id' | 'statement_id'>) => rows.push({ ...t, id: nextId++, statement_id: id })
      const dateIn = () => addDays(periodStart, int(0, Math.max(0, daysIn(periodStart, statementDate) - 1)))
      const closing = group.closedMonthsAgo !== undefined && i === 0

      const lateMonth = group.key === 'meadow' && monthsAgo === 7
      const paidInFull = !lateMonth
      if (previousTotal > 0) {
        const paid = paidInFull ? previousTotal : previousTotal - 420000
        push({
          card_id: group.cardIds[0]!,
          date: addDays(periodStart, int(2, 12)),
          description: 'PAYMENT RECEIVED - THANK YOU',
          merchant: 'Payment',
          category: 'Payment',
          amount: paid,
          direction: 'credit',
          kind: 'payment',
          reward: null,
        })
      }

      if (!closing) {
        for (const cardId of group.cardIds) {
          const profile = group.key === 'voyager3333' && cardId === 'icici-voyager-4444' ? PROFILES.voyager4444! : PROFILES[group.key]!
          for (const s of profile) {
            const visits = poisson(s.rate)
            for (let v = 0; v < visits; v += 1) {
              push({
                card_id: cardId,
                date: dateIn(),
                description: s.description,
                merchant: s.merchant,
                category: s.category,
                amount: amountIn(s.rupees),
                direction: 'debit',
                kind: 'purchase',
                reward: null,
              })
            }
          }
          for (const sub of SUBSCRIPTIONS.filter((p) => p.card_id === cardId)) {
            const price = sub.prices.length === 2 && monthsAgo < (sub.changedMonthsAgo ?? 0) ? sub.prices[1] : sub.prices[0]
            push({
              card_id: cardId,
              date: clampDay(periodStart, statementDate, sub.day),
              description: `${sub.merchant.toUpperCase()} SUBSCRIPTION`,
              merchant: sub.merchant,
              category: sub.category,
              amount: price * 100,
              direction: 'debit',
              kind: 'purchase',
              reward: null,
            })
          }
          for (const emi of EMIS.filter((e) => e.card_id === cardId)) {
            const n = emi.startMonthsAgo - monthsAgo + 1
            if (n >= 1 && n <= emi.tenure) {
              push({
                card_id: cardId,
                date: dateIn(),
                description: `${emi.description} ${n}/${emi.tenure}`,
                merchant: emi.description.replace(/^EMI /, ''),
                category: 'EMI',
                amount: emi.monthly,
                direction: 'debit',
                kind: 'emi',
                reward: null,
              })
            }
          }
        }
        if (rand() < 0.35) {
          push({
            card_id: group.cardIds[0]!,
            date: dateIn(),
            description: 'REFUND AMAZON PAY INDIA',
            merchant: 'Amazon',
            category: 'Shopping',
            amount: amountIn([250, 2400]),
            direction: 'credit',
            kind: 'refund',
            reward: null,
          })
        }
      }

      if (lateMonth) {
        const d = addDays(periodStart, 1)
        push({
          card_id: group.cardIds[0]!,
          date: d,
          description: 'LATE PAYMENT FEE',
          merchant: 'Late payment fee',
          category: 'Charges',
          amount: 110000,
          direction: 'debit',
          kind: 'fee',
          reward: null,
        })
        push({
          card_id: group.cardIds[0]!,
          date: d,
          description: 'FINANCE CHARGES',
          merchant: 'Finance charges',
          category: 'Charges',
          amount: 84250,
          direction: 'debit',
          kind: 'interest',
          reward: null,
        })
        push({
          card_id: group.cardIds[0]!,
          date: d,
          description: 'IGST @18% ON FEES AND CHARGES',
          merchant: 'GST',
          category: 'Charges',
          amount: 34965,
          direction: 'debit',
          kind: 'tax',
          reward: null,
        })
      }
      if (group.key === 'aurora' && monthsAgo === 5) {
        const d = dateIn()
        push({
          card_id: 'hdfc-aurora',
          date: d,
          description: 'AIRBNB * HMXQ2 USD 186.40',
          merchant: 'Airbnb',
          category: 'Travel',
          amount: 1592841,
          direction: 'debit',
          kind: 'purchase',
          reward: null,
        })
        push({
          card_id: 'hdfc-aurora',
          date: d,
          description: 'FOREIGN CURRENCY MARKUP FEE',
          merchant: 'Forex markup',
          category: 'Charges',
          amount: 31857,
          direction: 'debit',
          kind: 'fee',
          reward: null,
        })
        push({
          card_id: 'hdfc-aurora',
          date: d,
          description: 'IGST @18% ON MARKUP',
          merchant: 'GST',
          category: 'Charges',
          amount: 5734,
          direction: 'debit',
          kind: 'tax',
          reward: null,
        })
      }
      if (group.key === 'aurora' && monthsAgo === 14) {
        const d = dateIn()
        push({
          card_id: 'hdfc-aurora',
          date: d,
          description: 'ANNUAL MEMBERSHIP FEE',
          merchant: 'Annual fee',
          category: 'Charges',
          amount: 250000,
          direction: 'debit',
          kind: 'fee',
          reward: null,
        })
        push({
          card_id: 'hdfc-aurora',
          date: d,
          description: 'IGST @18% ON ANNUAL FEE',
          merchant: 'GST',
          category: 'Charges',
          amount: 45000,
          direction: 'debit',
          kind: 'tax',
          reward: null,
        })
      }
      if (group.key === 'summit' && i === 4) {
        const d = dateIn()
        push({
          card_id: 'axis-summit',
          date: d,
          description: 'ANNUAL FEE',
          merchant: 'Annual fee',
          category: 'Charges',
          amount: 300000,
          direction: 'debit',
          kind: 'fee',
          reward: null,
        })
        push({
          card_id: 'axis-summit',
          date: d,
          description: 'GST ON ANNUAL FEE',
          merchant: 'GST',
          category: 'Charges',
          amount: 54000,
          direction: 'debit',
          kind: 'tax',
          reward: null,
        })
      }
      const duplicate = group.key === 'voyager3333' && i === 0
      if (duplicate) {
        const d = addDays(statementDate, -4)
        for (let k = 0; k < 2; k += 1) {
          push({
            card_id: 'icici-voyager-4444',
            date: d,
            description: 'UBER INDIA SYSTEMS',
            merchant: 'Uber',
            category: 'Transport',
            amount: 43218,
            direction: 'debit',
            kind: 'purchase',
            reward: null,
          })
        }
      }

      // Per-row rewards, where the bank prints them.
      let earned = 0
      for (const t of rows) {
        if (t.direction !== 'debit' || t.kind !== 'purchase') continue
        const rupees = t.amount / 100
        let r: number
        if (group.key === 'voyager3333') r = Math.floor(rupees / 100) * 2
        else if (group.key === 'harbor')
          r = Math.floor(rupees * (t.merchant === 'Meesho' ? 0.05 : ['Swiggy', 'Uber', 'PVR', 'Cleartrip'].includes(t.merchant) ? 0.04 : 0.01))
        else if (group.key === 'aurora') r = Math.floor(rupees / 150) * 4
        else if (group.key === 'meadow') r = Math.floor(rupees * (['BigBasket', 'Croma', 'Nykaa', 'Westside'].includes(t.merchant) ? 0.05 : 0.015))
        else r = Math.floor(rupees / 200) * 10
        earned += r
        if (group.bank !== 'hdfc') t.reward = { amount: r, unit: group.unit }
      }
      if (group.key === 'harbor' && earned > 0 && !closing) {
        push({
          card_id: 'axis-harbor',
          date: addDays(periodStart, 3),
          description: 'CASHBACK CREDIT',
          merchant: 'Cashback',
          category: 'Cashback',
          amount: Math.round(earned * 0.9) * 100,
          direction: 'credit',
          kind: 'cashback',
          reward: null,
        })
      }

      rows.sort((a, b) => a.date.localeCompare(b.date) || a.id - b.id)
      const sum = (pred: (t: Txn) => boolean) => rows.filter(pred).reduce((s, t) => s + t.amount, 0)
      const credits = sum((t) => t.direction === 'credit')
      const purchases = sum((t) => t.direction === 'debit' && (t.kind === 'purchase' || t.kind === 'emi'))
      const finance = sum((t) => t.direction === 'debit' && (t.kind === 'fee' || t.kind === 'interest' || t.kind === 'tax'))
      const computed = previousTotal - credits + purchases + finance
      const misstated = group.key === 'harbor' && monthsAgo === 4
      const totalDue = Math.max(0, computed + (misstated ? 31240 : 0))
      const minimumDue = totalDue === 0 ? 0 : Math.max(Math.min(totalDue, 20000), round100(totalDue * 0.05) + finance)
      const bonus = group.key === 'aurora' && monthsAgo % 6 === 2 ? 500 : 0

      const checks = runChecks({ previous: previousTotal, credits, purchases, finance, totalDue, rows, paidInFull, misstated, unit: group.unit, earned })
      const isLatestUnpaid = i === 0 && group.closedMonthsAgo === undefined && addDays(dueDate, 0) >= today
      const paidOn = isLatestUnpaid ? null : lateMonth ? addDays(dueDate, 9) : addDays(dueDate, -int(1, 6))
      statements.push({
        id,
        bank: group.bank,
        product: group.product,
        card_ids: group.cardIds,
        statement_date: statementDate,
        period_start: periodStart,
        period_end: statementDate,
        due_date: dueDate,
        total_due: totalDue,
        minimum_due: minimumDue,
        previous_balance: previousTotal,
        payments_and_credits: credits,
        purchases_and_debits: purchases,
        finance_charges: finance,
        rewards: { earned, bonus, unit: group.unit },
        checks,
        worst: worstOf(checks),
        due_state: dueState(dueDate, paidOn, today),
        paid_on: paidOn,
      })
      txns.push(...rows)
      previousTotal = totalDue
    }
  }

  statements.sort((a, b) => b.statement_date.localeCompare(a.statement_date))
  return {
    today,
    cards: CARDS,
    statements,
    txns,
    subscriptions: SUBSCRIPTIONS,
    emis: EMIS,
    rewardValue: REWARD_VALUE,
    pending: pendingAlerts(today),
    notPosted: 2,
    lastSync: `${today}T06:00:00+05:30`,
    limits: LIMITS,
    fees: FEES,
  }
}

/**
 * Alert-email transactions newer than each card's latest statement. Comet has none yet, and
 * ••9090 is a card the registry does not know. Merchants are made up.
 */
function pendingAlerts(today: string): PendingTxn[] {
  const alert = (
    id: string,
    card_id: string | null,
    bank: Card['bank'],
    card_last4: string,
    daysAgo: number,
    time: string | null,
    merchant: string,
    rupees: number,
    channel: PendingTxn['channel'] = 'card',
  ): PendingTxn => ({ id, card_id, bank, card_last4, date: addDays(today, -daysAgo), time, merchant, amount: Math.round(rupees * 100), channel })
  return [
    alert('mock-alert-01', 'hdfc-aurora', 'hdfc', '1111', 0, '10:15:00', 'KITE CAFE INDIRANAGAR', 644),
    alert('mock-alert-02', 'hdfc-aurora', 'hdfc', '1111', 1, '20:05:11', 'PAPERLEAF BOOKS', 1899),
    alert('mock-alert-03', 'hdfc-meadow', 'hdfc', '2222', 2, null, '***************1234@hdfcbank', 700, 'upi'),
    alert('mock-alert-04', 'hdfc-meadow', 'hdfc', '2222', 6, '09:12:40', 'NORTHWIND GROCERS', 1842.5),
    alert('mock-alert-05', 'icici-voyager-3333', 'icici', '3333', 3, '14:05:00', 'TINYTRAIL HOLIDAYS', 2150),
    alert('mock-alert-06', 'icici-voyager-4444', 'icici', '4444', 0, '08:31:02', 'ORBIT CABS', 286),
    alert('mock-alert-07', 'axis-harbor', 'axis', '5555', 0, '09:30:00', 'LUMEN PHARMACY', 209),
    alert('mock-alert-08', 'axis-harbor', 'axis', '5555', 9, '18:20:00', 'HARBOUR FUELS', 640.5),
    alert('mock-alert-09', 'hdfc-comet', 'hdfc', '8888', 1, '13:20:45', 'SAFFRON KITCHEN', 1350),
    alert('mock-alert-10', null, 'hdfc', '9090', 4, '18:44:09', 'QUILL STATIONERS', 455),
  ]
}

function runChecks(s: {
  previous: Paise
  credits: Paise
  purchases: Paise
  finance: Paise
  totalDue: Paise
  rows: Txn[]
  paidInFull: boolean
  misstated: boolean
  unit: RewardUnit
  earned: number
}): CheckResult[] {
  const rupee = (p: Paise) => `₹${(p / 100).toLocaleString('en-IN', { minimumFractionDigits: 2 })}`
  const charges = s.rows.filter((t) => t.kind === 'fee' || t.kind === 'interest' || t.kind === 'tax')
  const dupes = findDuplicates(s.rows)
  const diff = s.previous - s.credits + s.purchases + s.finance - s.totalDue
  return [
    s.misstated
      ? {
          id: 'totals_reconcile',
          status: 'fail',
          message: `Summary is off by ${rupee(Math.abs(diff))}: the stated total due does not follow from the balance, payments and purchases.`,
        }
      : { id: 'totals_reconcile', status: 'pass', message: 'Previous balance, payments, purchases and charges add up to the total due.' },
    { id: 'rows_match_summary', status: 'pass', message: 'Transaction rows add up to the summary.' },
    s.paidInFull
      ? { id: 'last_bill_paid', status: 'pass', message: 'Last bill was paid in full.' }
      : { id: 'last_bill_paid', status: 'warn', message: 'Last bill was not paid in full, so interest is likely.' },
    charges.length
      ? { id: 'charges', status: 'warn', message: `Charges: ${charges.map((t) => `${t.merchant} ${rupee(t.amount)}`).join(', ')}.` }
      : { id: 'charges', status: 'pass', message: 'No fees, interest or GST.' },
    dupes.length
      ? { id: 'duplicates', status: 'warn', message: dupes.map((t) => `Possible duplicate: ${t.merchant} ${rupee(t.amount)} twice on ${t.date}.`).join(' ') }
      : { id: 'duplicates', status: 'pass', message: 'No duplicate charges.' },
    {
      id: 'rewards_reconcile',
      status: 'pass',
      message: s.unit === 'inr_cashback' ? `Cashback rows add up to ₹${s.earned.toLocaleString('en-IN')}.` : 'Reward total matches the statement.',
    },
  ]
}

/** Same card, amount and merchant within 2 days. Returns the second of each pair. */
export function findDuplicates(rows: Txn[]): Txn[] {
  const debits = rows.filter((t) => t.direction === 'debit' && t.kind === 'purchase')
  const found: Txn[] = []
  for (let i = 0; i < debits.length; i += 1) {
    for (let j = i + 1; j < debits.length; j += 1) {
      const a = debits[i]!
      const b = debits[j]!
      const gap = Math.abs(parseDate(a.date).getTime() - parseDate(b.date).getTime()) / 86_400_000
      if (a.card_id === b.card_id && a.amount === b.amount && a.merchant === b.merchant && gap <= 2) found.push(b)
    }
  }
  return found
}

const rank: Record<Status, number> = { pass: 0, warn: 1, fail: 2 }
export const worstOf = (checks: CheckResult[]): Status => checks.reduce<Status>((w, c) => (rank[c.status] > rank[w] ? c.status : w), 'pass')

function addMonthsToDate(iso: string, n: number): string {
  const d = parseDate(iso)
  const day = Math.min(d.getDate(), 28)
  const month = addMonths(monthOf(iso), n)
  return `${month}-${String(day).padStart(2, '0')}`
}

function monthDiff(from: string, to: string): number {
  const [fy, fm] = from.split('-').map(Number)
  const [ty, tm] = to.split('-').map(Number)
  return (ty! - fy!) * 12 + (tm! - fm!)
}

function daysIn(from: string, to: string): number {
  return Math.round((parseDate(to).getTime() - parseDate(from).getTime()) / 86_400_000) + 1
}

/** The date in [start, end] whose day of month is `day`, or the start when none is. */
function clampDay(start: string, end: string, day: number): string {
  const d = parseDate(start)
  while (toISODate(d) <= end) {
    if (d.getDate() === day) return toISODate(d)
    d.setDate(d.getDate() + 1)
  }
  return start
}
