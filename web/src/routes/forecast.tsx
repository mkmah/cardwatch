import { areaY, defineChart, lineY } from '@tanstack/charts'
import { scaleLinear } from '@tanstack/charts/scales/linear'
import { scalePoint } from '@tanstack/charts/scales/point'
import { tooltip } from '@tanstack/charts/tooltip'
import { useSuspenseQuery } from '@tanstack/react-query'
import { createFileRoute } from '@tanstack/react-router'
import { useMemo } from 'react'
import { forecastQuery, spendMonthlyQuery } from '@/api/queries'
import type { Forecast as ForecastData, MonthlySpend } from '@/api/types'
import { Money } from '@/components/money'
import { EmptyState, Page, routeError, routePending, Section } from '@/components/page'
import { Chart, ChartLegend } from '@/components/ui/chart'
import { addMonths, formatMonth, formatMonthLong, formatMonthShort, monthRange } from '@/lib/dates'
import { formatINR, formatINRShort } from '@/lib/money'

const HISTORY = 12

/** The last full months before the forecast. The month in between is still running, so it is left out. */
function historyWindow(forecastMonth: string) {
  return { from: addMonths(forecastMonth, -HISTORY - 1), to: addMonths(forecastMonth, -2) }
}

export const Route = createFileRoute('/forecast')({
  loader: async ({ context: { queryClient } }) => {
    const forecast = await queryClient.ensureQueryData(forecastQuery)
    const { from, to } = historyWindow(forecast.month)
    await queryClient.ensureQueryData(spendMonthlyQuery(from, to))
  },
  pendingComponent: routePending('Forecast', ['stats', 'chart']),
  errorComponent: routeError('Forecast'),
  component: Forecast,
})

function Forecast() {
  const { data: f } = useSuspenseQuery(forecastQuery)
  const { from, to } = historyWindow(f.month)
  const { data: monthly } = useSuspenseQuery(spendMonthlyQuery(from, to))

  if (f.months_of_history === 0) {
    return (
      <Page title="Forecast">
        <EmptyState title="Not enough history yet">A forecast needs at least one full month of statements. It appears after the next one arrives.</EmptyState>
      </Page>
    )
  }

  const fixed = f.fixed.subscriptions + f.fixed.emis
  return (
    <Page
      title="Forecast"
      description={`What ${formatMonthLong(f.month)} is likely to cost, from ${f.months_of_history} ${f.months_of_history === 1 ? 'month' : 'months'} of history.`}
    >
      <section aria-labelledby="forecast-total" className="grid gap-6 rounded-2xl border border-border bg-card p-5 shadow-sm sm:p-6 md:grid-cols-[1.2fr_1fr]">
        <div className="flex flex-col gap-2">
          <h2 id="forecast-total" className="text-sm text-muted-foreground">
            {formatMonthLong(f.month)}, most likely
          </h2>
          <p className="text-4xl font-semibold tracking-tight sm:text-5xl">
            <Money value={f.total.mid} variant="hero" />
          </p>
          <p className="text-sm text-muted-foreground">
            Likely between <Money value={f.total.low} className="text-foreground" /> and <Money value={f.total.high} className="text-foreground" />
          </p>
        </div>
        <Breakdown f={f} fixed={fixed} />
      </section>

      <Section
        title="Monthly spend and forecast"
        description={`Full months only; ${formatMonth(addMonths(f.month, -1))} is still running. The band is the middle half of past variable spend, on top of what is fixed.`}
      >
        <ForecastChart f={f} monthly={monthly} months={monthRange(from, to)} />
      </Section>
    </Page>
  )
}

/** Fixed plus variable, as a sum the eye can check. */
function Breakdown({ f, fixed }: { f: ForecastData; fixed: number }) {
  const rows: Array<[string, number, string?]> = [
    ['Subscriptions', f.fixed.subscriptions],
    ['EMIs', f.fixed.emis],
    ['Variable, median', f.variable.median, `${formatINR(f.variable.p25)} to ${formatINR(f.variable.p75)}`],
  ]
  return (
    <dl className="flex flex-col gap-2.5 text-sm md:border-l md:border-border md:pl-6">
      {rows.map(([label, value, hint]) => (
        <div key={label} className="flex items-baseline justify-between gap-4">
          <dt className="text-muted-foreground">
            {label}
            {hint && <span className="block text-xs">{hint}</span>}
          </dt>
          <dd>
            <Money value={value} />
          </dd>
        </div>
      ))}
      <div className="flex items-baseline justify-between gap-4 border-t border-border pt-2.5 font-medium">
        <dt>Fixed + median</dt>
        <dd>
          <Money value={fixed + f.variable.median} />
        </dd>
      </div>
    </dl>
  )
}

function ForecastChart({ f, monthly, months }: { f: ForecastData; monthly: MonthlySpend[]; months: string[] }) {
  const definition = useMemo(() => {
    // The axis spans two calendar years, so every label carries its year.
    const label = (m: string) => `${formatMonthShort(m)} ${m.slice(2, 4)}`
    const actual = months.map((m) => ({ month: m, label: label(m), rupees: monthly.filter((r) => r.month === m).reduce((s, r) => s + r.spend, 0) / 100 }))
    const last = actual[actual.length - 1]!
    // The band grows out of the last actual month into the forecast month.
    const band = [
      { month: last.month, label: last.label, low: last.rupees, mid: last.rupees, high: last.rupees },
      { month: f.month, label: label(f.month), low: f.total.low / 100, mid: f.total.mid / 100, high: f.total.high / 100 },
    ]
    return defineChart({
      marks: [
        areaY(band, { x: 'label', y1: 'low', y2: 'high', fill: 'var(--chart-1)', fillOpacity: 0.18 }),
        lineY(band, { x: 'label', y: 'mid', stroke: 'var(--chart-1)', strokeWidth: 2, strokeDasharray: '4 4', points: true }),
        lineY(actual, { x: 'label', y: 'rupees', stroke: 'var(--foreground)', strokeWidth: 2, points: true }),
      ],
      scales: {
        // The running month keeps its slot, empty, so the forecast sits one real month away.
        x: {
          scale: scalePoint<string>()
            .domain([...months.map(label), label(addMonths(f.month, -1)), label(f.month)])
            .padding(0.3),
        },
        y: { scale: scaleLinear, nice: true, grid: true, axis: { ticks: { count: 5, format: (v: number) => formatINRShort(v * 100) } } },
      },
      focus: 'nearest-x',
      tooltip: {
        use: tooltip,
        format: (point) => {
          const d = point.datum as { month: string; rupees?: number; low?: number; mid?: number; high?: number }
          if (d.rupees !== undefined) return `${formatMonth(d.month)}\nSpent ${formatINR(Math.round(d.rupees * 100))}`
          return `${formatMonth(d.month)}\nLikely ${formatINR(Math.round((d.mid ?? 0) * 100))}\n${formatINR(Math.round((d.low ?? 0) * 100))} to ${formatINR(Math.round((d.high ?? 0) * 100))}`
        },
      },
    })
  }, [f, monthly, months])
  return (
    <div className="flex flex-col gap-3">
      <Chart
        definition={definition}
        height={280}
        ariaLabel="Monthly spend with next month's forecast"
        ariaDescription={`Actual spend for ${months.length} months, then a forecast for ${formatMonth(f.month)} with its likely range.`}
      />
      <ChartLegend
        aria-label="Series"
        items={[
          { label: 'Spent', color: 'var(--foreground)' },
          { label: 'Forecast', color: 'var(--chart-1)' },
          { label: 'Likely range', color: 'color-mix(in oklab, var(--chart-1) 25%, transparent)' },
        ]}
      />
    </div>
  )
}
