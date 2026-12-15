import { useSuspenseQuery } from '@tanstack/react-query'
import { createFileRoute } from '@tanstack/react-router'
import { useMemo } from 'react'
import { cardsQuery, statementQuery } from '@/api/queries'
import type { StatementDetail, Txn } from '@/api/types'
import { CardsTag, CardTag } from '@/components/card-tag'
import { CategoryMenu } from '@/components/category-menu'
import { Money } from '@/components/money'
import { Page, routeError, routePending, Section, Stat } from '@/components/page'
import { PaidButton } from '@/components/paid-button'
import { ChecksBadge, DueBadge, StatusIcon } from '@/components/status'
import { createDataTableColumns, DataTable } from '@/components/ui/table'
import { daysBetween, formatDate, relativeDays, todayISO } from '@/lib/dates'
import { formatINR } from '@/lib/money'
import { cn } from '@/lib/utils'
import { rewardText } from '@/lib/rewards'

export const Route = createFileRoute('/statements/$id')({
  loader: ({ context: { queryClient }, params }) =>
    Promise.all([queryClient.ensureQueryData(statementQuery(params.id)), queryClient.ensureQueryData(cardsQuery)]),
  pendingComponent: routePending('Statement', ['stats', 'list', 'table']),
  errorComponent: routeError('Statement'),
  component: Statement,
})

/** HDFC writes off paise, so the summary may differ from the sum by up to ₹1. */
const TOLERANCE = 100

const CHECK_NAMES: Record<string, string> = {
  totals_reconcile: 'Summary adds up',
  rows_match_summary: 'Rows match the summary',
  last_bill_paid: 'Last bill paid in full',
  charges: 'Fees, interest and GST',
  duplicates: 'Duplicate charges',
  rewards_reconcile: 'Rewards add up',
}

function Statement() {
  const { id } = Route.useParams()
  const { data: s } = useSuspenseQuery(statementQuery(id))
  const today = todayISO()
  return (
    <Page
      title={`Statement of ${formatDate(s.statement_date)}`}
      description={
        <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <CardsTag ids={s.card_ids} />
          <span aria-hidden="true" className="hidden sm:inline">
            ·
          </span>
          <span>
            {formatDate(s.period_start)} to {formatDate(s.period_end)}
          </span>
        </span>
      }
      actions={
        <>
          <DueBadge state={s.due_state} />
          <PaidButton statement={s} />
        </>
      }
    >
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <Stat label="Total due">
          <Money value={s.total_due} />
        </Stat>
        <Stat label="Minimum due">
          <Money value={s.minimum_due} />
        </Stat>
        <Stat label="Due date" hint={s.paid_on ? `Paid ${formatDate(s.paid_on)}` : relativeDays(daysBetween(today, s.due_date))}>
          {formatDate(s.due_date)}
        </Stat>
        <Stat label="Rewards" hint={s.rewards?.bonus ? `${rewardText(s.rewards.bonus, s.rewards.unit)} bonus included` : undefined}>
          {s.rewards ? rewardText(s.rewards.earned + s.rewards.bonus, s.rewards.unit) : 'None stated'}
        </Stat>
      </div>

      <Section title="How the total is made" description="The statement's own summary, checked against itself">
        <Equation s={s} />
      </Section>

      <Section title="Checks" action={<ChecksBadge checks={s.checks} />}>
        <ul className="flex flex-col divide-y divide-border">
          {s.checks.map((c) => (
            <li key={c.id} className="flex items-start gap-3 py-2.5">
              <StatusIcon status={c.status} className="mt-0.5" />
              <div className="min-w-0 text-sm">
                <p className="font-medium">{CHECK_NAMES[c.id] ?? c.id}</p>
                <p className="text-muted-foreground">{c.message}</p>
              </div>
            </li>
          ))}
        </ul>
      </Section>

      <section aria-labelledby="txns" className="flex flex-col gap-3">
        <h2 id="txns" className="text-base font-semibold tracking-tight">
          {s.txns.length} transactions
        </h2>
        <Txns txns={s.txns} multiCard={s.card_ids.length > 1} />
      </section>
    </Page>
  )
}

function Equation({ s }: { s: StatementDetail }) {
  const computed = s.previous_balance - s.payments_and_credits + s.purchases_and_debits + s.finance_charges
  const diff = s.total_due - computed
  const ok = Math.abs(diff) <= TOLERANCE
  const terms: Array<{ op: string; label: string; value: number }> = [
    { op: '', label: 'Previous balance', value: s.previous_balance },
    { op: '−', label: 'Payments and credits', value: s.payments_and_credits },
    { op: '+', label: 'Purchases and debits', value: s.purchases_and_debits },
    { op: '+', label: 'Fees, interest and GST', value: s.finance_charges },
  ]
  return (
    <div className="flex flex-col gap-4">
      <ol aria-label="Reconciliation" className="grid gap-2 sm:grid-cols-[repeat(4,minmax(0,1fr))_auto_minmax(0,1fr)] sm:items-stretch sm:gap-0">
        {terms.map((t, i) => (
          <li
            key={t.label}
            className="flex items-center justify-between gap-3 sm:flex-col sm:items-start sm:justify-start sm:gap-1 sm:border-r sm:border-border sm:px-4 sm:first:pl-0"
          >
            <span className="text-xs text-muted-foreground">
              <span aria-hidden="true" className="mr-1 inline-block w-3 font-medium text-foreground">
                {t.op}
              </span>
              <span className="sr-only">{i === 0 ? '' : t.op === '−' ? 'minus ' : 'plus '}</span>
              {t.label}
            </span>
            <Money value={t.value} className={cn('text-sm sm:text-base', t.value === 0 && 'text-muted-foreground')} />
          </li>
        ))}
        <li aria-hidden="true" className="hidden items-center px-3 text-lg text-muted-foreground sm:flex">
          =
        </li>
        <li className="flex items-center justify-between gap-3 border-t border-border pt-2 sm:flex-col sm:items-start sm:justify-start sm:gap-1 sm:border-t-0 sm:pt-0">
          <span className="text-xs text-muted-foreground">
            <span className="sr-only">equals </span>Works out to
          </span>
          <Money value={computed} className="text-sm font-semibold sm:text-base" />
        </li>
      </ol>
      <p className={cn('flex items-start gap-2 rounded-lg px-3 py-2 text-sm', ok ? 'bg-success/10' : 'bg-destructive/10')}>
        <StatusIcon status={ok ? 'pass' : 'fail'} className="mt-0.5" />
        <span>
          The statement says <Money value={s.total_due} className="font-medium" />.{' '}
          {diff === 0
            ? 'It matches to the paisa.'
            : ok
              ? `It is within ₹1 (${formatINR(Math.abs(diff))}), which is the bank rounding off paise.`
              : `That is ${formatINR(Math.abs(diff))} ${diff > 0 ? 'more' : 'less'} than its own numbers add up to.`}
        </span>
      </p>
    </div>
  )
}

const col = createDataTableColumns<Txn>()

function Txns({ txns, multiCard }: { txns: Txn[]; multiCard: boolean }) {
  const columns = useMemo(
    () => [
      col.accessor('date', { header: 'Date', cell: (info) => formatDate(info.getValue()) }),
      col.accessor('merchant', {
        header: 'Merchant',
        cell: (info) => {
          const t = info.row.original
          return t.kind === 'purchase' || t.kind === 'emi' || t.kind === 'refund' ? (
            <CategoryMenu merchant={t.merchant} category={t.category} />
          ) : (
            <span className="font-medium">{t.merchant}</span>
          )
        },
      }),
      col.accessor((t) => (t.direction === 'credit' ? -t.amount : t.amount), {
        id: 'amount',
        header: 'Amount',
        meta: { numeric: true },
        cell: (info) => {
          const t = info.row.original
          return t.direction === 'credit' ? (
            <Money value={t.amount} signed className="text-[color-mix(in_oklab,var(--success)_80%,var(--foreground))] dark:text-success" />
          ) : (
            <Money value={t.amount} />
          )
        },
      }),
      col.accessor('category', { header: 'Category', cell: (info) => <span className="text-muted-foreground">{info.getValue()}</span> }),
      col.accessor('card_id', { header: 'Card', cell: (info) => <CardTag id={info.getValue()} /> }),
      col.accessor('description', {
        header: 'Description',
        cell: (info) => <span className="font-mono text-xs text-muted-foreground">{info.getValue()}</span>,
      }),
    ],
    [],
  )
  return (
    <DataTable
      label="Statement transactions"
      columns={columns}
      data={txns}
      getRowId={(t) => String(t.id)}
      pageSize={25}
      initialColumnVisibility={{ card_id: multiCard, description: false }}
      filterPlaceholder="Search this statement…"
      empty="No transactions on this statement."
    />
  )
}
