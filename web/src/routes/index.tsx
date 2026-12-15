import type * as React from 'react'
import { useSuspenseQuery } from '@tanstack/react-query'
import { createFileRoute, Link } from '@tanstack/react-router'
import { RefreshCw } from 'lucide-react'
import { cardsQuery, overviewQuery, useSync } from '@/api/queries'
import type { Card, DueState, FeeWaiver, LimitUse, Overview as OverviewData, Paise, StatementSummary, Status } from '@/api/types'
import { CardsTag, CardSwatch } from '@/components/card-tag'
import { Money } from '@/components/money'
import { EmptyState, Page, routeError, routePending } from '@/components/page'
import { PaidButton } from '@/components/paid-button'
import { StatusIcon, statusTone } from '@/components/status'
import { Button } from '@/components/ui/button'
import { toast } from '@/components/ui/toast'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { addDays, addOneMonth, daysBetween, formatDate, formatDay, formatDayMonth, formatMonthShort, todayISO } from '@/lib/dates'
import { feeLine, feeUnbilled, limitAsOf, limitLine, limitTone, usedShare } from '@/lib/limits'
import { formatINR } from '@/lib/money'
import { pendingLine } from '@/lib/pending'
import { cn } from '@/lib/utils'

export const Route = createFileRoute('/')({
  loader: ({ context: { queryClient } }) => Promise.all([queryClient.ensureQueryData(overviewQuery), queryClient.ensureQueryData(cardsQuery)]),
  pendingComponent: routePending('Overview', ['stats', 'list']),
  errorComponent: routeError('Overview'),
  component: Overview,
})

/** One statement and the active cards it covers, or one active card with no statement yet. */
interface Lane {
  key: string
  cards: Card[]
  statement: StatementSummary | null
  /** Unbilled spend from bank alert emails, summed over the lane's cards. Never part of a total. */
  pending: { count: number; amount: Paise }
  /** The card the unbilled view filters by, or undefined to list every card. */
  pendingCard: string | undefined
  /** The day the next statement should arrive, a month after the latest one, while that is still ahead. */
  next: string | null
  /** Credit limit use. Cards on one statement share one limit, so a lane has at most one. */
  limit: LimitUse | null
  /** Fee-waiver progress of each card in the lane that has an annual fee. */
  fees: Array<{ card: Card; fee: FeeWaiver }>
}

const isOpen = (s: StatementSummary | null): s is StatementSummary => s !== null && s.due_state !== 'paid'

function lanesOf(cards: OverviewData['cards'], today: string): Lane[] {
  const groups = new Map<string, OverviewData['cards']>()
  for (const c of cards.filter((c) => c.card.active)) {
    const key = c.latest?.id ?? c.card.id
    groups.set(key, [...(groups.get(key) ?? []), c])
  }
  const lanes = [...groups].map(([key, group]): Lane => {
    const statement = group[0]!.latest
    const spending = group.filter((c) => c.pending.count > 0)
    const next = statement && addOneMonth(statement.statement_date)
    return {
      key,
      cards: group.map((c) => c.card),
      statement,
      pending: { count: spending.reduce((n, c) => n + c.pending.count, 0), amount: spending.reduce((n, c) => n + c.pending.amount, 0) },
      pendingCard: spending.length === 1 ? spending[0]!.card.id : group.length === 1 ? group[0]!.card.id : undefined,
      next: next && next > today ? next : null,
      limit: group.find((c) => c.limit)?.limit ?? null,
      fees: group.flatMap((c) => (c.fee_waiver ? [{ card: c.card, fee: c.fee_waiver }] : [])),
    }
  })
  // What happens next comes first: an open statement's due date, else the next statement.
  const nextEvent = (l: Lane) => (isOpen(l.statement) ? l.statement.due_date : (l.next ?? '9999'))
  return lanes.sort((a, b) => nextEvent(a).localeCompare(nextEvent(b)))
}

function Overview() {
  const { data } = useSuspenseQuery(overviewQuery)
  const today = todayISO()
  const lanes = lanesOf(data.cards, today)
  const closed = data.cards.filter((c) => !c.card.active)
  return (
    <Page title="Overview" description={<SyncLine sync={data.sync} />} actions={<SyncButton />}>
      {data.cards.some((c) => c.latest) ? (
        <div className="flex flex-col gap-10">
          <Lead lanes={lanes} today={today} />
          <Attention data={data} lanes={lanes} />
          <Cycles lanes={lanes} today={today} />
          {closed.length > 0 && <Closed cards={closed} />}
        </div>
      ) : (
        <EmptyState title="No statements yet" action={<SyncButton />}>
          cardwatch reads credit card statements from Gmail every morning. Run a sync now, or ingest a PDF from the terminal.
        </EmptyState>
      )}
    </Page>
  )
}

const timeFmt = new Intl.DateTimeFormat('en-IN', { hour: 'numeric', minute: '2-digit' })

function SyncLine({ sync }: { sync: OverviewData['sync'] }) {
  if (!sync.last_gmail_sync) return <span>Not synced with Gmail yet.</span>
  const at = new Date(sync.last_gmail_sync)
  const day = daysBetween(todayISO(), at.toISOString().slice(0, 10))
  return (
    <span>
      Synced with Gmail {day === 0 ? 'today' : day === -1 ? 'yesterday' : formatDate(at.toISOString().slice(0, 10))} at {timeFmt.format(at)}
    </span>
  )
}

function SyncButton() {
  const sync = useSync()
  return (
    <Button
      variant="outline"
      size="sm"
      data-pending={sync.isPending || undefined}
      disabled={sync.isPending}
      onClick={() =>
        sync.mutate(undefined, {
          onSuccess: (r) =>
            r.errors.length
              ? toast.warning('Sync finished with errors', { description: r.errors.join(' ') })
              : toast.success(r.new_statements ? `${r.new_statements} new ${r.new_statements === 1 ? 'statement' : 'statements'}` : 'No new statements'),
          onError: (e) => toast.error('Sync failed', { description: e.message }),
        })
      }
    >
      <RefreshCw className={cn(sync.isPending && 'animate-spin')} />
      {sync.isPending ? 'Syncing' : 'Sync now'}
    </Button>
  )
}

const dueTone: Partial<Record<DueState, Status>> = { overdue: 'fail', due_today: 'fail', due_tomorrow: 'warn', due_soon: 'warn' }
const toneOf = (s: StatementSummary) => {
  const t = dueTone[s.due_state]
  return t && statusTone(t)
}

const plural = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`

/** "overdue by 2 days", "due today", "due in 3 days". */
function duePhrase(days: number): string {
  if (days < 0) return `overdue by ${plural(-days, 'day')}`
  if (days === 0) return 'due today'
  if (days === 1) return 'due tomorrow'
  return `due in ${days} days`
}

const upperFirst = (text: string) => text.charAt(0).toUpperCase() + text.slice(1)

/** "Overdue by 2 days", "Due today", "Due 16 Dec, in 3 days". */
function dueText(date: string, today: string): string {
  const days = daysBetween(today, date)
  return days > 1 ? `Due ${formatDayMonth(date)}, in ${days} days` : upperFirst(duePhrase(days))
}

/** The one fact that matters most right now, set large: what to pay next, or that nothing is owed. */
function Lead({ lanes, today }: { lanes: Lane[]; today: string }) {
  const open = lanes.flatMap((l) => (isOpen(l.statement) ? [l.statement] : [])).sort((a, b) => a.due_date.localeCompare(b.due_date))
  const first = open[0]
  if (!first) {
    const upcoming = lanes.filter((l) => l.next).sort((a, b) => a.next!.localeCompare(b.next!))[0]
    return (
      <section aria-label="Summary">
        <p className="text-[2rem] leading-tight font-semibold tracking-tight sm:text-5xl">All paid</p>
        {upcoming && (
          <p className="mt-3 text-muted-foreground">
            Next statement around {formatDayMonth(upcoming.next!)}, from {upcoming.cards[0]!.product}.
          </p>
        )}
      </section>
    )
  }
  const days = daysBetween(today, first.due_date)
  const total = open.reduce((n, s) => n + s.total_due, 0)
  const minimum = open.reduce((n, s) => n + s.minimum_due, 0)
  return (
    <section aria-label="Summary">
      <p className="text-[2rem] leading-tight font-semibold tracking-tight sm:text-5xl">
        <Money value={first.total_due} variant="hero" /> <span className={cn('font-medium text-muted-foreground', toneOf(first))}>{duePhrase(days)}</span>
      </p>
      <p className="mt-3 flex flex-wrap items-center gap-x-1.5 text-muted-foreground">
        <CardsTag ids={first.card_ids} className="text-foreground" />
        <span>
          {days < 0 ? 'was due' : 'on'} {formatDay(first.due_date)}.
        </span>
        {open.length === 1 && (
          <span>
            Minimum <Money value={first.minimum_due} className="text-foreground" />.
          </span>
        )}
      </p>
      {open.length > 1 && (
        <p className="mt-1 text-muted-foreground">
          <Money value={total} className="text-foreground" /> owed across {open.length} statements. Minimum{' '}
          <Money value={minimum} className="text-foreground" />.
        </p>
      )}
    </section>
  )
}

interface Problem {
  level: Status
  message: string
  cardIds?: string[]
  statementId?: string
}

/** Things to act on: failed or warning checks and an expired Gmail sign-in. Renders nothing when all is well. */
function Attention({ data, lanes }: { data: OverviewData; lanes: Lane[] }) {
  const shown = new Set(lanes.flatMap((l) => (l.statement ? [l.statement.id] : [])))
  const problems: Problem[] = [
    ...(data.sync.gmail_ok ? [] : [{ level: 'warn' as const, message: 'Gmail sign-in has expired. Run cardwatch login to fetch new statements.' }]),
    ...lanes.flatMap(({ statement: s }) =>
      s
        ? s.checks.filter((c) => c.status !== 'pass').map((c) => ({ level: c.status, message: upperFirst(c.message), cardIds: s.card_ids, statementId: s.id }))
        : [],
    ),
    // Due dates already lead the page, so only alerts about statements not shown below stay.
    ...data.alerts
      .filter((a) => a.statement_id && !shown.has(a.statement_id))
      .map((a) => ({ level: a.level, message: a.message, statementId: a.statement_id })),
  ]
  if (problems.length === 0) return null
  const order: Record<Status, number> = { fail: 0, warn: 1, pass: 2 }
  return (
    <section aria-label="Needs attention" className="-mt-4 flex flex-col">
      <ul className="flex flex-col divide-y divide-border overflow-hidden rounded-xl border border-border bg-card shadow-xs">
        {problems
          .sort((a, b) => order[a.level] - order[b.level])
          .map((p, i) => {
            const body = (
              <>
                <StatusIcon status={p.level} className="mt-0.5" />
                <span className="flex min-w-0 flex-wrap items-center gap-x-2 text-sm">
                  {p.cardIds && <CardsTag ids={p.cardIds} className="font-medium" />}
                  <span>{p.message}</span>
                </span>
              </>
            )
            const row = 'flex items-start gap-3 px-4 py-3'
            return (
              <li key={i}>
                {p.statementId ? (
                  <Link
                    to="/statements/$id"
                    params={{ id: p.statementId }}
                    className={cn(row, 'outline-none hover:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset')}
                  >
                    {body}
                  </Link>
                ) : (
                  <div className={row}>{body}</div>
                )}
              </li>
            )
          })}
      </ul>
      {problems.some((p) => p.level === 'fail') && (
        <Button variant="link" size="xs" className="self-end px-0" render={<Link to="/charges" />}>
          See every check
        </Button>
      )}
    </section>
  )
}

/** The span of days the lanes draw, padded so marks never sit on the edge. */
function windowOf(lanes: Lane[], today: string) {
  const dates = lanes.flatMap((l) => [...(l.statement ? [l.statement.period_start, l.statement.due_date] : []), ...(l.next ? [l.next] : [])])
  const min = (xs: string[]) => xs.reduce((a, b) => (a < b ? a : b))
  const max = (xs: string[]) => xs.reduce((a, b) => (a > b ? a : b))
  // At most 75 days back and 45 ahead, so one stale statement cannot squeeze the rest.
  const start = addDays(max([min([addDays(today, -14), ...dates]), addDays(today, -75)]), -3)
  const end = addDays(min([max([addDays(today, 14), ...dates]), addDays(today, 45)]), 3)
  const days = daysBetween(start, end)
  return { start, end, at: (date: string) => Math.min(100, Math.max(0, (daysBetween(start, date) / days) * 100)) }
}

type Span = ReturnType<typeof windowOf>

// Rows share the section's columns through subgrid, so every track lines up and the action column takes only the width it needs.
const row = 'col-span-full grid grid-cols-subgrid'

/** Each statement on one shared calendar: the billed period, the due date, spend since, and the next statement. */
function Cycles({ lanes, today }: { lanes: Lane[]; today: string }) {
  const span = windowOf(lanes, today)
  const months: string[] = []
  for (let m = addOneMonth(`${span.start.slice(0, 7)}-01`); m < span.end; m = addOneMonth(m)) months.push(m)
  const labels = [
    ...months.filter((m) => Math.abs(span.at(m) - span.at(today)) > 7).map((m) => ({ date: m, text: formatMonthShort(m.slice(0, 7)), now: false })),
    { date: today, text: 'Today', now: true },
  ]
  return (
    <section aria-labelledby="cycles-title" className="grid grid-cols-[minmax(0,1fr)_auto] gap-x-6 sm:grid-cols-[minmax(0,14rem)_minmax(0,1fr)_7.5rem_auto]">
      <Legend />
      <div className={cn(row, 'items-end gap-y-2 pb-2')}>
        <h2 id="cycles-title" className="text-sm font-medium">
          Cards
        </h2>
        <div aria-hidden="true" className="relative col-span-2 h-4 text-[11px] sm:col-span-1">
          {labels.map((l) => (
            <span
              key={l.date}
              className={cn('absolute -translate-x-1/2 whitespace-nowrap', l.now ? 'font-medium text-foreground' : 'text-muted-foreground')}
              style={{ left: `${span.at(l.date)}%` }}
            >
              {l.text}
            </span>
          ))}
        </div>
      </div>
      <ul className={cn(row, 'divide-y divide-border border-y border-border')}>
        {lanes.map((l) => (
          <LaneRow key={l.key} lane={l} today={today} span={span} months={months} />
        ))}
      </ul>
    </section>
  )
}

function LaneRow({ lane, today, span, months }: { lane: Lane; today: string; span: Span; months: string[] }) {
  const s = lane.statement
  const open = isOpen(s)
  const pending = pendingLine(lane.pending, s?.statement_date ?? null)
  const ids = lane.cards.map((c) => c.id)
  return (
    <li className={cn(row, 'items-center gap-y-2 py-3.5')}>
      <div className="min-w-0">
        {s ? (
          <Link
            to="/statements/$id"
            params={{ id: s.id }}
            className="rounded-sm text-sm font-medium outline-none hover:underline hover:decoration-border hover:underline-offset-4 focus-visible:ring-2 focus-visible:ring-ring"
          >
            <CardsTag ids={ids} />
          </Link>
        ) : (
          <CardsTag ids={ids} className="text-sm font-medium" />
        )}
        <p className="mt-1 pl-[1.125rem] text-xs text-muted-foreground">
          {!s ? (
            'No statement yet'
          ) : s.due_state !== 'paid' ? (
            <span className={toneOf(s)}>{dueText(s.due_date, today)}</span>
          ) : (
            `Statement ${formatDayMonth(s.statement_date)}${s.paid_on ? `, paid ${formatDayMonth(s.paid_on)}` : ''}`
          )}
          {pending && (
            <>
              <br />
              <Link
                to="/transactions"
                search={{ view: 'unbilled', card: lane.pendingCard }}
                className="underline decoration-dotted decoration-border underline-offset-4 hover:text-foreground hover:decoration-current"
                title={`From ${plural(lane.pending.count, 'bank alert email')}. Not on a statement yet and not in any total.`}
              >
                {pending}
              </Link>
            </>
          )}
        </p>
        <LaneFacts lane={lane} />
      </div>
      <Track lane={lane} today={today} span={span} months={months} className="col-span-2 row-start-2 sm:col-span-1 sm:col-start-2 sm:row-start-1" />
      {s && (
        <div className="col-start-2 row-start-1 self-start text-right text-sm sm:col-start-3 sm:self-center">
          <p className="flex items-center justify-end gap-1.5">
            {s.worst !== 'pass' && <StatusIcon status={s.worst} />}
            <Money value={s.total_due} className={open ? 'font-medium' : 'text-muted-foreground'} />
          </p>
          {open && (
            <p className="mt-1 text-xs text-muted-foreground">
              Minimum <Money value={s.minimum_due} />
            </p>
          )}
        </div>
      )}
      {open && <PaidButton compact statement={s} className="col-span-2 row-start-3 justify-self-end sm:col-span-1 sm:col-start-4 sm:row-start-1" />}
    </li>
  )
}

/** Quiet lines under a lane's dates: credit limit use and fee-waiver progress, each only when known. */
function LaneFacts({ lane }: { lane: Lane }) {
  if (!lane.limit && lane.fees.length === 0) return null
  return (
    <ul className="mt-1.5 flex flex-col gap-1 pl-[1.125rem] text-xs text-muted-foreground">
      {lane.limit && (
        <li>
          <LimitLine limit={lane.limit} />
        </li>
      )}
      {lane.fees.map(({ card, fee }) => {
        const unbilled = feeUnbilled(fee)
        return (
          <li key={card.id}>
            {lane.cards.length > 1 && card.last4 && `••${card.last4} `}
            {feeLine(fee)}
            {unbilled && <span className="text-muted-foreground/80"> {unbilled}</span>}
          </li>
        )
      })}
    </ul>
  )
}

const meterFill: Record<Status | 'neutral', string> = {
  neutral: 'bg-muted-foreground/50',
  pass: 'bg-muted-foreground/50',
  warn: 'bg-warning',
  fail: 'bg-destructive',
}

/** "₹50,123 of ₹2,00,000 used" with a thin meter. The reading's date shows on hover. */
function LimitLine({ limit }: { limit: LimitUse }) {
  const share = usedShare(limit)
  return (
    <Tooltip>
      <TooltipTrigger render={<span tabIndex={-1} aria-label={limitLine(limit)} className="flex cursor-default flex-wrap items-center gap-x-2 gap-y-1" />}>
        <span className="whitespace-nowrap">{limitLine(limit)}</span>
        <span aria-hidden="true" className="h-1 w-12 shrink-0 overflow-hidden rounded-full bg-border">
          <span className={cn('block h-full rounded-full', meterFill[limitTone(share) ?? 'neutral'])} style={{ width: `${share * 100}%` }} />
        </span>
      </TooltipTrigger>
      <TooltipContent>{limitAsOf(limit)}</TooltipContent>
    </Tooltip>
  )
}

/**
 * A hoverable mark on a lane, with a hit area larger than what it draws. Out of the tab order and
 * hidden from assistive tech, since the row's text says everything the lane shows.
 */
function Mark({ label, className, style, children }: { label: string; className?: string; style?: React.CSSProperties; children: React.ReactNode }) {
  return (
    <Tooltip>
      <TooltipTrigger render={<span tabIndex={-1} className={cn('absolute top-1/2 flex cursor-default items-center', className)} style={style} />}>
        {children}
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  )
}

/** One lane of the calendar. Decorative: the row's text says everything it shows. */
function Track({ lane, today, span, months, className }: { lane: Lane; today: string; span: Span; months: string[]; className?: string }) {
  const s = lane.statement
  const color = lane.cards[0]!.color
  const at = (date: string) => `${span.at(date)}%`
  const from = s ? s.statement_date : addDays(today, -21)
  return (
    <div aria-hidden="true" className={cn('relative h-5 sm:-my-3.5 sm:h-auto sm:self-stretch', className)}>
      <span className="absolute inset-x-0 top-1/2 h-px bg-border" />
      {months.map((m) => (
        <span key={m} className="absolute inset-y-0 w-px bg-border/70" style={{ left: at(m) }} />
      ))}
      <span className="absolute inset-y-0 w-px bg-foreground/30" style={{ left: at(today) }} />
      {s && (
        <Mark
          label={`Billed ${formatDayMonth(s.period_start)} to ${formatDayMonth(s.statement_date)}. Statement ${formatDay(s.statement_date)}, ${formatINR(s.total_due)}`}
          className="h-4 -translate-y-1/2"
          style={{ left: at(s.period_start), width: `${span.at(s.statement_date) - span.at(s.period_start)}%` }}
        >
          <span className={cn('h-1.5 w-full rounded-full', !isOpen(s) && 'opacity-35')} style={{ background: color }} />
        </Mark>
      )}
      {lane.pending.count > 0 && (
        <Mark
          label={`${formatINR(lane.pending.amount)} unbilled ${s ? `since ${formatDayMonth(s.statement_date)}` : 'so far'}, from ${plural(lane.pending.count, 'bank alert email')}`}
          className="h-4 -translate-y-1/2"
          style={{ left: at(from), width: `${span.at(today) - span.at(from)}%` }}
        >
          <span
            className={cn('h-0 w-full border-t-2 border-dashed', !s && '[mask-image:linear-gradient(to_right,transparent,black)]')}
            style={{ borderColor: color }}
          />
        </Mark>
      )}
      {s && (
        <Mark
          label={
            s.paid_on
              ? `Due ${formatDay(s.due_date)}. Paid ${formatDay(s.paid_on)}`
              : `${upperFirst(duePhrase(daysBetween(today, s.due_date)))}, ${formatDay(s.due_date)}`
          }
          className="size-4 -translate-x-1/2 -translate-y-1/2 justify-center"
          style={{ left: at(s.due_date) }}
        >
          <span
            className={cn(
              'size-2.5 rounded-full border-2 border-current bg-background',
              isOpen(s) ? (toneOf(s) ?? 'text-foreground') : 'text-muted-foreground/60',
            )}
          />
        </Mark>
      )}
      {lane.next && (
        <Mark
          label={`Next statement around ${formatDay(lane.next)}`}
          className="h-4 w-3 -translate-x-1/2 -translate-y-1/2 justify-center"
          style={{ left: at(lane.next) }}
        >
          <span className="h-3 w-0.5 rounded-full bg-muted-foreground/60" />
        </Mark>
      )}
    </div>
  )
}

function Legend() {
  return (
    <ul aria-hidden="true" className="col-span-full mb-4 flex flex-wrap gap-x-5 gap-y-1 text-xs text-muted-foreground">
      <li className="flex items-center gap-2">
        <span className="h-1.5 w-4 rounded-full bg-muted-foreground/60" />
        Billed period
      </li>
      <li className="flex items-center gap-2">
        <span className="w-4 border-t-2 border-dashed border-muted-foreground/60" />
        Unbilled, from bank alert emails and not in any total
      </li>
      <li className="flex items-center gap-2">
        <span className="size-2.5 rounded-full border-2 border-current" />
        Due date
      </li>
      <li className="flex items-center gap-2">
        <span className="h-3 w-0.5 rounded-full bg-muted-foreground/60" />
        Next statement
      </li>
    </ul>
  )
}

function Closed({ cards }: { cards: OverviewData['cards'] }) {
  return (
    <section aria-label="Closed cards" className="-mt-4 text-xs text-muted-foreground">
      <ul className="flex flex-wrap gap-x-6 gap-y-1.5">
        {cards.map((c) => (
          <li key={c.card.id} className="flex items-center gap-2">
            <CardSwatch color={c.card.color} className="opacity-50" />
            <span>
              {c.card.product} {c.card.last4 && `••${c.card.last4}`}, closed
              {c.latest && (
                <>
                  . Last statement{' '}
                  <Link to="/statements/$id" params={{ id: c.latest.id }} className="underline decoration-border underline-offset-4 hover:decoration-current">
                    {formatDate(c.latest.statement_date)}
                  </Link>
                </>
              )}
            </span>
          </li>
        ))}
      </ul>
    </section>
  )
}
