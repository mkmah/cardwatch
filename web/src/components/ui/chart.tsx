import * as React from 'react'
import type { ChartValue } from '@tanstack/charts'
import { Chart as ChartPrimitive, type ChartProps as ChartPrimitiveProps } from '@tanstack/charts/react'
import { tooltip } from '@tanstack/charts/tooltip'
import { renderElement, type RenderProp } from '@ui-sdk/react/primitive'
import { cn } from '@/lib/utils'

/** The series colors, in order. The chart item's tokens set them for light and dark. */
const chartPalette = ['var(--chart-1)', 'var(--chart-2)', 'var(--chart-3)', 'var(--chart-4)', 'var(--chart-5)', 'var(--chart-6)'] as const

/**
 * A color scale for a fixed set of series: pass the result as a definition's `color`. Each name
 * keeps its palette slot when data is filtered, and `ChartLegend` with the same names matches it.
 */
function chartColors<const T extends string>(domain: readonly T[]): { domain: T[]; range: string[] } {
  return { domain: [...domain], range: domain.map((_, i) => chartPalette[i % chartPalette.length]!) }
}

// TanStack Charts' default theme draws text, axes and grid in `currentColor` at its own opacities, and
// series, tooltip and focus chrome from these variables. They point at Lumen's tokens, so the chart
// follows light and dark with no change to its definition.
const container =
  'relative w-full font-sans text-xs text-foreground [--ts-chart-1:var(--chart-1)] [--ts-chart-2:var(--chart-2)] [--ts-chart-3:var(--chart-3)] [--ts-chart-4:var(--chart-4)] [--ts-chart-5:var(--chart-5)] [--ts-chart-6:var(--chart-6)] [--ts-chart-focus-fill:var(--background)] [--ts-chart-tooltip-background:var(--popover)] [--ts-chart-tooltip-color:var(--popover-foreground)] [--ts-chart-tooltip-border:1px_solid_var(--border)] [--ts-chart-tooltip-border-radius:calc(var(--radius)_-_2px)] [--ts-chart-tooltip-shadow:var(--elevation-3)] [--ts-chart-tooltip-padding:0.5rem_0.625rem] [--ts-chart-tooltip-font:inherit] [--ts-chart-tooltip-active-row-background:var(--accent)] [--ts-chart-tooltip-active-row-border-radius:calc(var(--radius)_-_4px)]'

type ChartProps<TDatum, TX extends ChartValue, TY extends ChartValue> = ChartPrimitiveProps<TDatum, TX, TY>

/**
 * A TanStack Chart in Lumen's colors. Pass any definition from `defineChart`: the chart adds the
 * built-in tooltip unless the definition sets `tooltip` (`false` turns it off), and fills its
 * container's width. Give it `height` or `aspectRatio`.
 */
function Chart<TDatum, TX extends ChartValue = ChartValue, TY extends ChartValue = ChartValue>({ definition, className, ...props }: ChartProps<TDatum, TX, TY>) {
  const withTooltip = React.useMemo(() => (definition.tooltip === undefined ? { ...definition, tooltip } : definition), [definition])
  return (
    <div data-slot="chart" className={cn(container, className)}>
      <ChartPrimitive definition={withTooltip} {...props} />
    </div>
  )
}

type LegendItem = string | { label: string; color?: string }

/**
 * Names the series. Items take the palette in order, as `chartColors` assigns it, unless they carry
 * a `color`. It is HTML, so screen readers read it and it wraps with the page.
 */
function ChartLegend({ items, className, render, ...props }: React.ComponentProps<'ul'> & { items: readonly LegendItem[]; render?: RenderProp }) {
  return renderElement(
    'ul',
    {
      ...props,
      'data-slot': 'chart-legend',
      className: cn('flex flex-wrap items-center justify-center gap-x-4 gap-y-1.5 text-xs text-muted-foreground', className),
      children: items.map((item, i) => {
        const { label, color } = typeof item === 'string' ? { label: item, color: undefined } : item
        return (
          <li key={label} data-slot="chart-legend-item" className="flex items-center gap-1.5">
            <span aria-hidden="true" className="size-2.5 shrink-0 rounded-[3px]" style={{ background: color ?? chartPalette[i % chartPalette.length] }} />
            {label}
          </li>
        )
      }),
    },
    render,
  )
}

export { Chart, ChartLegend, chartColors, chartPalette, type ChartProps }
