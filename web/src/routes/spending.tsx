import { barY, defineChart } from '@tanstack/charts'
import { scaleBand } from '@tanstack/charts/scales/band'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { tooltip } from '@tanstack/charts/tooltip'
import { useQuery, useSuspenseQuery } from '@tanstack/react-query'
import { createFileRoute, Link, useNavigate } from '@tanstack/react-router'
import { ArrowDownRight, ArrowUpRight } from 'lucide-react'
import { useMemo } from 'react'
import { cardsQuery, categoriesQuery, merchantsQuery, spendMonthlyQuery } from '@/api/queries'
import type { CategorySpend, MonthlySpend } from '@/api/types'
import { FilterSelect } from '@/components/filter-select'
import { Money } from '@/components/money'
import { EmptyState, Page, routeError, routePending, Section, Stat } from '@/components/page'
import { Chart, ChartLegend } from '@/components/ui/chart'
import { Skeleton } from '@/components/ui/skeleton'
import { cardBook, type CardBook } from '@/lib/cards'
import { addMonths, formatMonth, formatMonthLong, formatMonthShort, monthOf, monthRange, todayISO } from '@/lib/dates'
import { formatINR, formatINRShort, percentChange } from '@/lib/money'
import { cn } from '@/lib/utils'

const RANGES = [12, 18, 24] as const
type Range = (typeof RANGES)[number]

interface SpendingSearch {
  card?: string
  month?: string
  months?: Range
}

const isMonth = (v: unknown): v is string => typeof v === 'string' && /^\d{4}-\d{2}$/.test(v)

export const Route = createFileRoute('/spending')({
  validateSearch: (s: Record<string, unknown>): SpendingSearch => ({
    card: typeof s.card === 'string' && s.card ? s.card : undefined,
    month: isMonth(s.month) ? s.month : undefined,
    months: RANGES.includes(Number(s.months) as Range) && Number(s.months) !== 12 ? (Number(s.months) as Range) : undefined,
  }),
  loaderDeps: ({ search }) => ({ months: search.months ?? 12 }),
  loader: ({ context: { queryClient }, deps }) => {
    const { from, to } = monthsWindow(deps.months)
    return Promise.all([queryClient.ensureQueryData(spendMonthlyQuery(from, to)), queryClient.ensureQueryData(cardsQuery)])
  },
  pendingComponent: routePending('Spending', ['chart', 'list']),
  errorComponent: routeError('Spending'),
  component: Spending,
})

function monthsWindow(months: number) {
  const to = monthOf(todayISO())
  return { from: addMonths(to, -(months - 1)), to }
}

function Spending() {
  const search = Route.useSearch()
  const navigate = useNavigate({ from: Route.fullPath })
  const months = search.months ?? 12
  const { from, to } = monthsWindow(months)
  const { data: monthly } = useSuspenseQuery(spendMonthlyQuery(from, to))
  const { data: cardList } = useSuspenseQuery(cardsQuery)
  const cards = useMemo(() => cardBook(cardList), [cardList])
  // The current month is still running, so the last full month is the default.
  const defaultMonth = addMonths(to, -1)
  const month = search.month && search.month >= from && search.month <= to ? search.month : defaultMonth
  const set = (patch: Partial<SpendingSearch>) => navigate({ search: (prev) => ({ ...prev, ...patch }), replace: true })

  const rows = useMemo(() => (search.card ? monthly.filter((r) => r.card_id === search.card) : monthly), [monthly, search.card])
  const total = (m: string) => rows.filter((r) => r.month === m).reduce((s, r) => s + r.spend, 0)
  const thisMonth = total(month)
  const lastMonth = total(addMonths(month, -1))
  const allMonths = useMemo(() => monthRange(from, to), [from, to])
  const average = allMonths.reduce((s, m) => s + total(m), 0) / allMonths.length

  const filters = (
    <>
      <FilterSelect
        label="Card"
        value={search.card ?? ''}
        onChange={(v) => set({ card: v || undefined })}
        options={[{ value: '', label: 'All cards' }, ...cardList.map((c) => ({ value: c.id, label: cards.label(c.id) }))]}
        className="w-44"
      />
      <FilterSelect
        label="Months shown"
        value={String(months)}
        onChange={(v) => set({ months: v === '12' ? undefined : (Number(v) as Range) })}
        options={RANGES.map((r) => ({ value: String(r), label: `${r} months` }))}
        className="w-32"
      />
    </>
  )

  if (monthly.length === 0) {
    return (
      <Page title="Spending" actions={filters}>
        <EmptyState title="No spending yet">Spending appears once a statement with purchases is in.</EmptyState>
      </Page>
    )
  }

  return (
    <Page
      title="Spending"
      description={`${formatMonth(from)} to ${formatMonth(to)}${search.card ? `, ${cards.label(search.card)}` : ', all cards'}`}
      actions={filters}
    >
      <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
        <Stat label={formatMonthLong(month)} hint={<Change now={thisMonth} before={lastMonth} />}>
          <Money value={thisMonth} />
        </Stat>
        <Stat label={formatMonthLong(addMonths(month, -1))}>
          <Money value={lastMonth} />
        </Stat>
        <Stat label={`Monthly average, ${months} months`} className="col-span-2 sm:col-span-1">
          <Money value={Math.round(average)} />
        </Stat>
      </div>

      <Section title="Monthly spend by card" description="Purchases, EMIs and charges, less refunds. Select a bar to see that month.">
        <MonthlyChart rows={rows} months={allMonths} cards={cards} onMonth={(m) => set({ month: m === defaultMonth ? undefined : m })} />
      </Section>

      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="text-base font-semibold tracking-tight">{formatMonthLong(month)}</h2>
        <FilterSelect
          label="Month"
          value={month}
          onChange={(v) => set({ month: v === defaultMonth ? undefined : v })}
          options={[...allMonths].reverse().map((m) => ({ value: m, label: m === to ? `${formatMonth(m)}, so far` : formatMonth(m) }))}
          className="w-36"
        />
      </div>
      <div className="grid gap-4 lg:grid-cols-5">
        <Section title="Categories" description="Change from the month before" className="lg:col-span-3">
          <Categories month={month} card={search.card} />
        </Section>
        <Section title="Top merchants" className="lg:col-span-2">
          <Merchants month={month} card={search.card} />
        </Section>
      </div>
    </Page>
  )
}

function Change({ now, before }: { now: number; before: number }) {
  const pct = percentChange(now, before)
  if (pct === null) return <span>Nothing the month before</span>
  const up = pct > 0
  const Icon = up ? ArrowUpRight : ArrowDownRight
  return (
    <span>
      <Icon aria-hidden="true" className="mr-0.5 inline size-3.5 align-[-0.2em]" />
      {Math.abs(pct).toFixed(0)}% {up ? 'more' : 'less'} than the month before
    </span>
  )
}

function MonthlyChart({ rows, months, cards, onMonth }: { rows: MonthlySpend[]; months: string[]; cards: CardBook; onMonth: (month: string) => void }) {
  const year = Number(months[months.length - 1]!.slice(0, 4))
  const ids = useMemo(() => cards.list.map((c) => c.id).filter((id) => rows.some((r) => r.card_id === id)), [cards, rows])
  const definition = useMemo(() => {
    const labels = months.map((m) => formatMonthShort(m, year))
    const data = rows
      .filter((r) => r.spend > 0)
      .map((r) => ({ month: r.month, label: formatMonthShort(r.month, year), card: cards.label(r.card_id), rupees: r.spend / 100 }))
    return defineChart({
      marks: [barY(data, { x: 'label', y: 'rupees', color: 'card' })],
      scales: {
        x: { scale: scaleBand<string>().domain(labels).padding(0.25) },
        y: { scale: scaleLinear, nice: true, grid: true, axis: { ticks: { count: 5, format: (v: number) => formatINRShort(v * 100) } } },
      },
      color: { domain: ids.map((id) => cards.label(id)), range: ids.map((id) => cards.color(id)) },
      focus: 'group-x',
      tooltip: {
        use: tooltip,
        formatGroup: (points) => {
          const head = points[0]?.datum.month
          const sum = points.reduce((s, p) => s + p.datum.rupees, 0)
          return [
            head ? formatMonth(head) : '',
            ...points.map((p) => `${p.datum.card}  ${formatINR(Math.round(p.datum.rupees * 100))}`),
            `Total  ${formatINR(Math.round(sum * 100))}`,
          ].join('\n')
        },
      },
    })
  }, [rows, months, cards, ids, year])
  return (
    <div className="flex flex-col gap-3">
      <Chart
        definition={definition}
        height={280}
        ariaLabel="Monthly spend by card"
        ariaDescription={`Stacked bars for ${months.length} months, one segment per card.`}
        onSelect={(point) => {
          const month = (point?.datum as { month?: string } | undefined)?.month
          if (month) onMonth(month)
        }}
      />
      <ChartLegend aria-label="Cards" items={ids.map((id) => ({ label: cards.label(id), color: cards.color(id) }))} />
    </div>
  )
}

function Categories({ month, card }: { month: string; card?: string }) {
  const { data, isPending, isError } = useQuery(categoriesQuery(month, card))
  if (isPending) return <ListSkeleton />
  if (isError) return <p className="text-sm text-destructive">Could not load categories.</p>
  const rows = data.filter((c) => c.spend > 0)
  const stopped = data.filter((c) => c.spend <= 0 && c.prev_month > 0)
  if (rows.length === 0) return <p className="py-6 text-center text-sm text-muted-foreground">No spending in {formatMonth(month)}.</p>
  const max = Math.max(...rows.map((r) => r.spend))
  return (
    <div className="flex flex-col gap-4">
      <ul className="flex flex-col gap-3">
        {rows.map((c) => (
          <CategoryRow key={c.category} row={c} max={max} month={month} card={card} />
        ))}
      </ul>
      {stopped.length > 0 && (
        <p className="text-xs text-muted-foreground">
          Nothing this month on {stopped.map((c) => `${c.category} (${formatINRShort(c.prev_month)} the month before)`).join(', ')}.
        </p>
      )}
    </div>
  )
}

function CategoryRow({ row, max, month, card }: { row: CategorySpend; max: number; month: string; card?: string }) {
  const pct = percentChange(row.spend, row.prev_month)
  const diff = row.spend - row.prev_month
  return (
    <li>
      <Link
        to="/transactions"
        search={{ category: row.category, card, month }}
        className="-mx-2 grid grid-cols-[1fr_auto] gap-x-3 gap-y-1.5 rounded-lg px-2 py-1.5 outline-none hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring"
      >
        <span className="truncate text-sm font-medium">{row.category}</span>
        <Money value={row.spend} className="text-right text-sm" />
        <span aria-hidden="true" className="h-1.5 overflow-hidden rounded-full bg-muted">
          <span className="block h-full rounded-full bg-foreground/70" style={{ width: `${max > 0 ? Math.max(0, (row.spend / max) * 100) : 0}%` }} />
        </span>
        <span className={cn('text-right text-xs', diff > 0 ? 'text-foreground' : 'text-muted-foreground')}>
          {pct === null
            ? 'new'
            : diff === 0
              ? 'same'
              : `${diff >= 0 ? '+' : '−'}${formatINRShort(Math.abs(diff)).replace('-', '')} (${diff >= 0 ? '+' : '−'}${Math.abs(pct).toFixed(0)}%)`}
        </span>
      </Link>
    </li>
  )
}

function Merchants({ month, card }: { month: string; card?: string }) {
  const { data, isPending, isError } = useQuery(merchantsQuery({ from: `${month}-01`, to: month, limit: 8, card }))
  if (isPending) return <ListSkeleton />
  if (isError) return <p className="text-sm text-destructive">Could not load merchants.</p>
  if (data.length === 0) return <p className="py-6 text-center text-sm text-muted-foreground">No purchases in {formatMonth(month)}.</p>
  return (
    <ol className="flex flex-col divide-y divide-border">
      {data.map((m, i) => (
        <li key={m.merchant} className="flex items-center gap-3 py-2 text-sm">
          <span className="w-4 text-right text-xs text-muted-foreground">{i + 1}</span>
          <span className="min-w-0 flex-1 truncate">{m.merchant}</span>
          <span className="text-xs text-muted-foreground">{m.count}×</span>
          <Money value={m.spend} className="w-24 text-right" />
        </li>
      ))}
    </ol>
  )
}

function ListSkeleton() {
  return (
    <div className="flex flex-col gap-3">
      {[0, 1, 2, 3, 4].map((i) => (
        <Skeleton key={i} className="h-8" />
      ))}
    </div>
  )
}
