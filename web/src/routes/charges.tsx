import { barY, defineChart } from '@tanstack/charts'
import { scaleBand } from '@tanstack/charts/scales/band'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { tooltip } from '@tanstack/charts/tooltip'
import { useSuspenseQuery } from '@tanstack/react-query'
import { createFileRoute, Link } from '@tanstack/react-router'
import { useMemo } from 'react'
import { cardsQuery, chargesQuery, statementsQuery } from '@/api/queries'
import type { CheckResult, StatementSummary, Txn } from '@/api/types'
import { CardsTag, CardTag } from '@/components/card-tag'
import { Money } from '@/components/money'
import { EmptyState, Page, routeError, routePending, Section, Stat } from '@/components/page'
import { StatusIcon } from '@/components/status'
import { Chart, ChartLegend } from '@/components/ui/chart'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { addMonths, formatDate, formatMonth, formatMonthShort, monthOf, monthRange, todayISO } from '@/lib/dates'
import { formatINR, formatINRShort } from '@/lib/money'

export const Route = createFileRoute('/charges')({
  loader: ({ context: { queryClient } }) =>
    Promise.all([queryClient.ensureQueryData(chargesQuery()), queryClient.ensureQueryData(statementsQuery()), queryClient.ensureQueryData(cardsQuery)]),
  pendingComponent: routePending('Charges & checks', ['stats', 'chart', 'list']),
  errorComponent: routeError('Charges & checks'),
  component: Charges,
})

const KINDS = { fee: 'Fees', interest: 'Interest', tax: 'GST' } as const
type ChargeKind = keyof typeof KINDS
const kindColor: Record<ChargeKind, string> = { fee: 'var(--chart-3)', interest: 'var(--chart-5)', tax: 'var(--chart-6)' }

function Charges() {
  const { data } = useSuspenseQuery(chargesQuery())
  const { data: statements } = useSuspenseQuery(statementsQuery())
  const flagged = statements.flatMap((s) => s.checks.filter((c) => c.status !== 'pass').map((c) => ({ statement: s, check: c })))
  const duplicates = flagged.filter((f) => f.check.id === 'duplicates')
  const others = flagged.filter((f) => f.check.id !== 'duplicates' && f.check.id !== 'charges')
  const total = data.charges.reduce((s, t) => s + t.amount, 0)

  if (statements.length === 0) {
    return (
      <Page title="Charges & checks">
        <EmptyState title="Nothing checked yet">Each statement is checked for hidden charges, duplicates and arithmetic as it arrives.</EmptyState>
      </Page>
    )
  }

  return (
    <Page title="Charges & checks" description={`${statements.length} statements checked. Fees, interest and GST are money you can usually avoid.`}>
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
        {data.yearly.map((y) => (
          <Stat key={y.year} label={`Charges in ${y.year}`}>
            <Money value={y.total} />
          </Stat>
        ))}
        <Stat label="All charges" hint={`${data.charges.length} rows`}>
          <Money value={total} />
        </Stat>
        <Stat label="Checks needing a look" hint={`${flagged.filter((f) => f.check.status === 'fail').length} failed`}>
          {others.length + duplicates.length}
        </Stat>
      </div>

      <Section title="Charges by month" description="Last 18 months">
        {data.charges.length === 0 ? (
          <p className="py-6 text-center text-sm text-muted-foreground">No fees, interest or GST in this period.</p>
        ) : (
          <ChargesChart charges={data.charges} />
        )}
      </Section>

      <div className="grid gap-4 lg:grid-cols-2">
        <Section title="Failed and warned checks" description="From every statement, newest first">
          <CheckList items={others} empty="Every statement passed its checks." />
        </Section>
        <Section title="Possible duplicates" description="Same card, merchant and amount within 2 days">
          <CheckList items={duplicates} empty="No duplicate charges found." />
        </Section>
      </div>

      {data.charges.length > 0 && (
        <Section title="Every charge" contentClassName="px-0 group-data-[size=sm]/card:px-0">
          <Table aria-label="Charges">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead>Date</TableHead>
                <TableHead>Charge</TableHead>
                <TableHead numeric>Amount</TableHead>
                <TableHead>Kind</TableHead>
                <TableHead>Card</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {data.charges.map((t) => (
                <TableRow key={t.id}>
                  <TableCell>{formatDate(t.date)}</TableCell>
                  <TableCell>
                    <Link
                      to="/statements/$id"
                      params={{ id: t.statement_id }}
                      className="font-medium underline decoration-border underline-offset-4 hover:decoration-current"
                    >
                      {t.description}
                    </Link>
                  </TableCell>
                  <TableCell numeric>
                    <Money value={t.amount} />
                  </TableCell>
                  <TableCell className="text-muted-foreground">{KINDS[t.kind as ChargeKind] ?? t.kind}</TableCell>
                  <TableCell>
                    <CardTag id={t.card_id} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </Section>
      )}
    </Page>
  )
}

function ChargesChart({ charges }: { charges: Txn[] }) {
  const definition = useMemo(() => {
    const to = monthOf(todayISO())
    const months = monthRange(addMonths(to, -17), to)
    const year = Number(to.slice(0, 4))
    const sums = new Map<string, number>()
    for (const t of charges) {
      const key = `${monthOf(t.date)}|${t.kind}`
      sums.set(key, (sums.get(key) ?? 0) + t.amount)
    }
    const rows = [...sums]
      .map(([key, paise]) => {
        const [month, kind] = key.split('|') as [string, ChargeKind]
        return { month, label: formatMonthShort(month, year), kind: KINDS[kind], rupees: paise / 100 }
      })
      .filter((r) => months.includes(r.month))
    const kinds = Object.keys(KINDS) as ChargeKind[]
    return defineChart({
      marks: [barY(rows, { x: 'label', y: 'rupees', color: 'kind' })],
      scales: {
        x: {
          scale: scaleBand<string>()
            .domain(months.map((m) => formatMonthShort(m, year)))
            .padding(0.3),
        },
        y: { scale: scaleLinear, nice: true, grid: true, axis: { ticks: { count: 4, format: (v: number) => formatINRShort(v * 100) } } },
      },
      color: { domain: kinds.map((k) => KINDS[k]), range: kinds.map((k) => kindColor[k]) },
      focus: 'group-x',
      tooltip: {
        use: tooltip,
        formatGroup: (points) =>
          [formatMonth(points[0]?.datum.month ?? ''), ...points.map((p) => `${p.datum.kind}  ${formatINR(Math.round(p.datum.rupees * 100))}`)].join('\n'),
      },
    })
  }, [charges])
  return (
    <div className="flex flex-col gap-3">
      <Chart
        definition={definition}
        height={220}
        ariaLabel="Fees, interest and GST by month"
        ariaDescription="Stacked bars for 18 months; the table below lists every charge."
      />
      <ChartLegend aria-label="Kinds" items={(Object.keys(KINDS) as ChargeKind[]).map((k) => ({ label: KINDS[k], color: kindColor[k] }))} />
    </div>
  )
}

function CheckList({ items, empty }: { items: Array<{ statement: StatementSummary; check: CheckResult }>; empty: string }) {
  if (items.length === 0) return <p className="py-6 text-center text-sm text-muted-foreground">{empty}</p>
  return (
    <ul className="flex flex-col divide-y divide-border">
      {items.map(({ statement, check }) => (
        <li key={`${statement.id}-${check.id}`}>
          <Link
            to="/statements/$id"
            params={{ id: statement.id }}
            className="-mx-2 flex items-start gap-2.5 rounded-lg px-2 py-2.5 outline-none hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring"
          >
            <StatusIcon status={check.status} className="mt-0.5" />
            <span className="flex min-w-0 flex-col gap-0.5 text-sm">
              <span className="flex flex-wrap items-center gap-x-2 text-xs text-muted-foreground">
                <CardsTag ids={statement.card_ids} />
                <span>{formatDate(statement.statement_date)}</span>
              </span>
              <span>{check.message}</span>
            </span>
          </Link>
        </li>
      ))}
    </ul>
  )
}
