import { useSuspenseQuery } from '@tanstack/react-query'
import { createFileRoute } from '@tanstack/react-router'
import { cardsQuery, recurringQuery } from '@/api/queries'
import type { Subscription } from '@/api/types'
import { CardTag } from '@/components/card-tag'
import { Money } from '@/components/money'
import { EmptyState, Page, routeError, routePending, Section, Stat } from '@/components/page'
import { Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { formatDate, formatMonth } from '@/lib/dates'
import { formatINR } from '@/lib/money'

export const Route = createFileRoute('/recurring')({
  loader: ({ context: { queryClient } }) => Promise.all([queryClient.ensureQueryData(recurringQuery), queryClient.ensureQueryData(cardsQuery)]),
  pendingComponent: routePending('Subscriptions & EMIs', ['stats', 'table']),
  errorComponent: routeError('Subscriptions & EMIs'),
  component: Recurring,
})

function Recurring() {
  const { data } = useSuspenseQuery(recurringQuery)
  const { subscriptions, emis } = data
  if (subscriptions.length === 0 && emis.length === 0) {
    return (
      <Page title="Subscriptions & EMIs">
        <EmptyState title="Nothing recurring found">A merchant shows up here after it charges the same card in two or more months.</EmptyState>
      </Page>
    )
  }
  const monthlySubs = subscriptions.reduce((s, x) => s + x.monthly, 0)
  const activeEmis = emis.filter((e) => e.months_left !== 0)
  const monthlyEmis = activeEmis.reduce((s, e) => s + e.monthly, 0)
  const emiLeft = activeEmis.reduce((s, e) => s + e.monthly * (e.months_left ?? 0), 0)
  const sorted = [...subscriptions].sort((a, b) => b.monthly - a.monthly)

  return (
    <Page title="Subscriptions & EMIs" description="What your cards pay every month without you doing anything.">
      <div className="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <Stat label="Subscriptions a month" hint={`${subscriptions.length} active`}>
          <Money value={monthlySubs} />
        </Stat>
        <Stat label="Subscriptions a year">
          <Money value={data.annual_subscription_cost} />
        </Stat>
        <Stat label="EMIs a month" hint={`${activeEmis.length} running`}>
          <Money value={monthlyEmis} />
        </Stat>
        <Stat label="EMIs still to pay">
          <Money value={emiLeft} />
        </Stat>
      </div>

      <Section
        title="Subscriptions"
        description="Price history shows every charge seen; a step means the price changed."
        contentClassName="px-0 group-data-[size=sm]/card:px-0"
      >
        {sorted.length === 0 ? (
          <p className="px-4 py-6 text-center text-sm text-muted-foreground">No subscriptions found.</p>
        ) : (
          <Table aria-label="Subscriptions">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead>Merchant</TableHead>
                <TableHead numeric>Monthly</TableHead>
                <TableHead numeric>A year</TableHead>
                <TableHead>Card</TableHead>
                <TableHead>Price history</TableHead>
                <TableHead>Last charged</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {sorted.map((s) => (
                <TableRow key={`${s.merchant}-${s.card_id}`}>
                  <TableCell className="font-medium">{s.merchant}</TableCell>
                  <TableCell numeric>
                    <Money value={s.monthly} />
                  </TableCell>
                  <TableCell numeric>
                    <Money value={s.monthly * 12} />
                  </TableCell>
                  <TableCell>
                    <CardTag id={s.card_id} />
                  </TableCell>
                  <TableCell>
                    <PriceHistory sub={s} />
                  </TableCell>
                  <TableCell className="text-muted-foreground">
                    {formatDate(s.last_charged)}
                    <span className="block text-xs">{s.months_seen} months seen</span>
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
            <TableFooter>
              <TableRow className="hover:bg-transparent">
                <TableCell>Total</TableCell>
                <TableCell numeric>
                  <Money value={monthlySubs} />
                </TableCell>
                <TableCell numeric>
                  <Money value={data.annual_subscription_cost} />
                </TableCell>
                <TableCell colSpan={3} />
              </TableRow>
            </TableFooter>
          </Table>
        )}
      </Section>

      <Section title="EMIs" contentClassName="px-0 group-data-[size=sm]/card:px-0">
        {emis.length === 0 ? (
          <p className="px-4 py-6 text-center text-sm text-muted-foreground">No EMIs running.</p>
        ) : (
          <Table aria-label="EMIs">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead>Purchase</TableHead>
                <TableHead numeric>Monthly</TableHead>
                <TableHead numeric>Months left</TableHead>
                <TableHead numeric>Still to pay</TableHead>
                <TableHead>Card</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {emis.map((e) => (
                <TableRow key={`${e.description}-${e.card_id}`}>
                  <TableCell className="font-medium">{e.description.replace(/^EMI /, '')}</TableCell>
                  <TableCell numeric>
                    <Money value={e.monthly} />
                  </TableCell>
                  <TableCell numeric>{e.months_left ?? 'Unknown'}</TableCell>
                  <TableCell numeric>{e.months_left === null ? '–' : <Money value={e.monthly * e.months_left} />}</TableCell>
                  <TableCell>
                    <CardTag id={e.card_id} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        )}
      </Section>
    </Page>
  )
}

/** A step line of every charge, with the latest change named in words. */
function PriceHistory({ sub }: { sub: Subscription }) {
  const points = sub.price_history
  const change = [...points].reverse().find((p, i, arr) => arr[i + 1] && arr[i + 1]!.amount !== p.amount)
  const before = change ? points[points.indexOf(change) - 1] : undefined
  const min = Math.min(...points.map((p) => p.amount))
  const max = Math.max(...points.map((p) => p.amount))
  const w = 96
  const h = 20
  const y = (a: number) => (max === min ? h / 2 : h - 2 - ((a - min) / (max - min)) * (h - 4))
  const step = points.length > 1 ? w / (points.length - 1) : w
  const d = points.map((p, i) => (i === 0 ? `M0 ${y(p.amount).toFixed(1)}` : `H${(i * step).toFixed(1)} V${y(p.amount).toFixed(1)}`)).join(' ')
  return (
    <span className="flex items-center gap-3">
      <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} aria-hidden="true" className="shrink-0 overflow-visible">
        <path d={d} fill="none" stroke="currentColor" strokeWidth="1.5" className="text-muted-foreground" />
        <circle cx={w} cy={y(points[points.length - 1]?.amount ?? 0)} r="2" className="fill-foreground" />
      </svg>
      <span className="text-xs text-muted-foreground">
        {change && before ? `${formatINR(before.amount)} to ${formatINR(change.amount)} in ${formatMonth(change.month)}` : 'No change'}
      </span>
    </span>
  )
}
