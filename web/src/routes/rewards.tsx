import { barY, defineChart } from '@tanstack/charts'
import { scaleBand } from '@tanstack/charts/scales/band'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { tooltip } from '@tanstack/charts/tooltip'
import { useSuspenseQuery } from '@tanstack/react-query'
import { createFileRoute } from '@tanstack/react-router'
import { useMemo } from 'react'
import { cardsQuery, rewardsQuery } from '@/api/queries'
import type { MonthlyReward } from '@/api/types'
import { CardSwatch, CardTag } from '@/components/card-tag'
import { Money } from '@/components/money'
import { EmptyState, Page, routeError, routePending, Section } from '@/components/page'
import { Chart, ChartLegend } from '@/components/ui/chart'
import { createDataTableColumns, DataTable } from '@/components/ui/table'
import { cardBook, type CardBook } from '@/lib/cards'
import { formatMonth, formatMonthShort, monthRange } from '@/lib/dates'
import { formatINR, formatINRShort, formatINRWhole } from '@/lib/money'
import { rewardText } from '@/lib/rewards'

export const Route = createFileRoute('/rewards')({
  loader: ({ context: { queryClient } }) => Promise.all([queryClient.ensureQueryData(rewardsQuery), queryClient.ensureQueryData(cardsQuery)]),
  pendingComponent: routePending('Rewards', ['stats', 'chart', 'table']),
  errorComponent: routeError('Rewards'),
  component: Rewards,
})

function Rewards() {
  const { data } = useSuspenseQuery(rewardsQuery)
  const { data: cardList } = useSuspenseQuery(cardsQuery)
  const cards = useMemo(() => cardBook(cardList), [cardList])
  const ids = useMemo(() => cardList.map((c) => c.id).filter((id) => data.some((r) => r.card_id === id)), [cardList, data])
  const tableColumns = useMemo(() => columns(cards), [cards])
  const rows = useMemo(
    () => [...data].sort((a, b) => b.month.localeCompare(a.month) || cards.label(a.card_id).localeCompare(cards.label(b.card_id))),
    [data, cards],
  )

  if (data.length === 0) {
    return (
      <Page title="Rewards">
        <EmptyState title="No rewards yet">Points, NeuCoins and cashback show here as statements arrive.</EmptyState>
      </Page>
    )
  }

  const perCard = ids.map((id) => {
    const rows = data.filter((r) => r.card_id === id)
    return { id, unit: rows[0]?.unit ?? 'points', earned: rows.reduce((s, r) => s + r.earned, 0), inr: rows.reduce((s, r) => s + r.inr_value, 0) }
  })
  const totalInr = perCard.reduce((s, c) => s + c.inr, 0)

  return (
    <Page title="Rewards" description={`Worth about ${formatINRWhole(totalInr)} across ${perCard.length} cards, valued at each program's usual rate.`}>
      <ul className="grid grid-cols-2 gap-3 lg:grid-cols-3">
        {perCard.map((c) => (
          <li key={c.id} className="flex min-w-0 flex-col gap-1 rounded-xl border border-border bg-card p-4 shadow-xs">
            <span className="flex items-center gap-2 text-xs text-muted-foreground">
              <CardSwatch color={cards.color(c.id)} />
              <span className="truncate">{cards.label(c.id)}</span>
            </span>
            <span className="text-lg font-semibold tracking-tight">
              <Money value={c.inr} />
            </span>
            <span className="text-xs text-muted-foreground">{rewardText(c.earned, c.unit)}</span>
          </li>
        ))}
      </ul>

      <Section title="Value earned each month">
        <RewardsChart data={data} ids={ids} cards={cards} />
      </Section>

      <Section
        title="Per card per month"
        contentClassName="px-0 group-data-[size=sm]/card:px-0 [&_[data-slot=data-table-toolbar]]:px-4 [&_[data-slot=data-table-pagination]]:px-4 [&_[data-slot=data-table-frame]]:rounded-none [&_[data-slot=data-table-frame]]:border-x-0 [&_[data-slot=data-table-frame]]:shadow-none"
      >
        <DataTable
          label="Rewards"
          columns={tableColumns}
          data={rows}
          getRowId={(r) => `${r.month}-${r.card_id}`}
          pageSize={12}
          filterPlaceholder="Filter by card…"
        />
      </Section>
    </Page>
  )
}

const col = createDataTableColumns<MonthlyReward>()
const columns = (cards: CardBook) => [
  col.accessor('month', { header: 'Month', cell: (info) => formatMonth(info.getValue()) }),
  col.accessor((r) => cards.label(r.card_id), { id: 'card', header: 'Card', cell: (info) => <CardTag id={info.row.original.card_id} /> }),
  col.accessor('inr_value', { header: '₹ value', meta: { numeric: true }, cell: (info) => <Money value={info.getValue()} /> }),
  col.accessor('earned', {
    header: 'Earned',
    meta: { numeric: true },
    cell: (info) => <span className="text-muted-foreground">{rewardText(info.getValue(), info.row.original.unit)}</span>,
  }),
]

function RewardsChart({ data, ids, cards }: { data: MonthlyReward[]; ids: string[]; cards: CardBook }) {
  const definition = useMemo(() => {
    const months = monthRange(data[0]!.month, data[data.length - 1]!.month)
    const year = Number(months[months.length - 1]!.slice(0, 4))
    const rows = data
      .filter((r) => r.inr_value > 0)
      .map((r) => ({
        month: r.month,
        label: formatMonthShort(r.month, year),
        card: cards.label(r.card_id),
        rupees: r.inr_value / 100,
        earned: rewardText(r.earned, r.unit),
      }))
    return defineChart({
      marks: [barY(rows, { x: 'label', y: 'rupees', color: 'card' })],
      scales: {
        x: {
          scale: scaleBand<string>()
            .domain(months.map((m) => formatMonthShort(m, year)))
            .padding(0.25),
        },
        y: { scale: scaleLinear, nice: true, grid: true, axis: { ticks: { count: 4, format: (v: number) => formatINRShort(v * 100) } } },
      },
      color: { domain: ids.map((id) => cards.label(id)), range: ids.map((id) => cards.color(id)) },
      focus: 'group-x',
      tooltip: {
        use: tooltip,
        formatGroup: (points) =>
          [
            formatMonth(points[0]?.datum.month ?? ''),
            ...points.map((p) => `${p.datum.card}  ${formatINR(Math.round(p.datum.rupees * 100))} (${p.datum.earned})`),
          ].join('\n'),
      },
    })
  }, [data, ids, cards])
  return (
    <div className="flex flex-col gap-3">
      <Chart
        definition={definition}
        height={240}
        ariaLabel="Reward value by month and card"
        ariaDescription="Stacked bars of the rupee value earned each month; the table below lists each value."
      />
      <ChartLegend aria-label="Cards" items={ids.map((id) => ({ label: cards.label(id), color: cards.color(id) }))} />
    </div>
  )
}
