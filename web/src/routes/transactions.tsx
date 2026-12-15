import { useQuery } from '@tanstack/react-query'
import { createFileRoute, useNavigate } from '@tanstack/react-router'
import { X } from 'lucide-react'
import { useMemo } from 'react'
import { cardsQuery, pendingQuery, txnsQuery } from '@/api/queries'
import type { Txn, TxnFilters, TxnKind } from '@/api/types'
import { CardTag } from '@/components/card-tag'
import { CATEGORIES, CategoryMenu } from '@/components/category-menu'
import { FilterSelect } from '@/components/filter-select'
import { Money } from '@/components/money'
import { Page, routeError, routePending } from '@/components/page'
import { Button } from '@/components/ui/button'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { UnbilledList } from '@/components/unbilled-list'
import { createDataTableColumns, DataTable } from '@/components/ui/table'
import { useCards, type CardBook } from '@/lib/cards'
import { addDays, addMonths, formatDate, formatMonth, monthOf, todayISO } from '@/lib/dates'
import { formatCount } from '@/lib/money'

const KINDS: Record<TxnKind, string> = {
  purchase: 'Purchase',
  payment: 'Payment',
  refund: 'Refund',
  cashback: 'Cashback',
  fee: 'Fee',
  interest: 'Interest',
  tax: 'GST',
  emi: 'EMI',
}

/** The server caps nothing, but the table pages in the browser; this many rows is plenty for one filter. */
const LIMIT = 2000

/** Billed rows come from statements and are the truth. Unbilled rows come from alert emails. */
type View = 'billed' | 'unbilled'

interface TxnSearch {
  view?: 'unbilled'
  q?: string
  card?: string
  category?: string
  kind?: TxnKind
  month?: string
}

const str = (v: unknown) => (typeof v === 'string' && v ? v : undefined)

export const Route = createFileRoute('/transactions')({
  validateSearch: (s: Record<string, unknown>): TxnSearch => ({
    view: s.view === 'unbilled' ? 'unbilled' : undefined,
    q: str(s.q),
    card: str(s.card),
    category: str(s.category),
    kind: typeof s.kind === 'string' && s.kind in KINDS ? (s.kind as TxnKind) : undefined,
    month: typeof s.month === 'string' && /^\d{4}-\d{2}$/.test(s.month) ? s.month : undefined,
  }),
  loaderDeps: ({ search: { card, category, kind, month } }) => ({ card, category, kind, month }),
  loader: ({ context: { queryClient }, deps }) =>
    Promise.all([
      queryClient.ensureQueryData(cardsQuery),
      queryClient.ensureQueryData(txnsQuery(filtersOf(deps))),
      queryClient.prefetchQuery(pendingQuery(deps.card)),
    ]),
  pendingComponent: routePending('Transactions', ['table']),
  errorComponent: routeError('Transactions'),
  component: Transactions,
})

function filtersOf({ card, category, kind, month }: Omit<TxnSearch, 'q'>): TxnFilters {
  return {
    card,
    category,
    kind,
    from: month ? `${month}-01` : undefined,
    to: month ? addDays(`${addMonths(month, 1)}-01`, -1) : undefined,
    page: 1,
    page_size: LIMIT,
  }
}

const col = createDataTableColumns<Txn>()

function columnsFor(cards: CardBook) {
  return [
    col.accessor('date', { header: 'Date', cell: (info) => formatDate(info.getValue()) }),
    col.accessor('merchant', {
      header: 'Merchant',
      cell: (info) => <CategoryMenu merchant={info.getValue()} category={info.row.original.category} />,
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
    col.accessor((t) => cards.label(t.card_id), { id: 'card', header: 'Card', cell: (info) => <CardTag id={info.row.original.card_id} /> }),
    col.accessor((t) => KINDS[t.kind], { id: 'kind', header: 'Kind', cell: (info) => <span className="text-muted-foreground">{info.getValue()}</span> }),
    col.accessor('description', { header: 'Description', cell: (info) => <span className="font-mono text-xs text-muted-foreground">{info.getValue()}</span> }),
  ]
}

function Transactions() {
  const search = Route.useSearch()
  const navigate = useNavigate({ from: Route.fullPath })
  const cards = useCards()
  const { data, isFetching, isPending } = useQuery(txnsQuery(filtersOf(search)))
  const unbilled = useQuery(pendingQuery(search.card)).data
  const view: View = search.view ?? 'billed'
  const columns = useMemo(() => columnsFor(cards), [cards])
  const set = (patch: Partial<TxnSearch>) => navigate({ search: (prev) => ({ ...prev, ...patch }), replace: true })

  const thisMonth = monthOf(todayISO())
  const months = Array.from({ length: 24 }, (_, i) => addMonths(thisMonth, -i))
  const categories = [...new Set([...CATEGORIES, ...(data?.rows.map((t) => t.category) ?? []), ...(search.category ? [search.category] : [])])].sort()
  const filtered = Boolean(search.card || search.category || search.kind || search.month || search.q)
  const unbilledCount = unbilled?.rows.length ?? 0
  const rows = data?.rows ?? []

  return (
    <Page
      title="Transactions"
      fill
      description={
        view === 'unbilled'
          ? 'Spent since the last statement, as the bank emailed it. Rough until the statement arrives.'
          : data?.total
            ? `${formatCount(data.total)} ${data.total === 1 ? 'row' : 'rows'}${search.month ? ` in ${formatMonth(search.month)}` : ''} from statements. Choose a merchant's name to change its category everywhere.`
            : undefined
      }
    >
      <Tabs value={view} onValueChange={(v) => set({ view: v === 'unbilled' ? 'unbilled' : undefined })} className="gap-4 sm:min-h-0 sm:flex-1">
        <div className="flex shrink-0 flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
          <TabsList className="shrink-0">
            <TabsTrigger value="billed">
              Billed{data ? <span className="text-muted-foreground tabular-nums">{formatCount(data.total)}</span> : null}
            </TabsTrigger>
            <TabsTrigger value="unbilled">
              Unbilled{unbilledCount > 0 && <span className="text-muted-foreground tabular-nums">{formatCount(unbilledCount)}</span>}
            </TabsTrigger>
          </TabsList>
          <div className="grid grid-cols-2 gap-2 sm:flex sm:flex-wrap sm:items-center">
            <FilterSelect
              label="Card"
              value={search.card ?? ''}
              onChange={(v) => set({ card: v || undefined })}
              options={[{ value: '', label: 'All cards' }, ...cards.list.map((c) => ({ value: c.id, label: cards.label(c.id) }))]}
              className="w-full sm:w-44"
            />
            {view === 'billed' && (
              <>
                <FilterSelect
                  label="Month"
                  value={search.month ?? ''}
                  onChange={(v) => set({ month: v || undefined })}
                  options={[{ value: '', label: 'Any month' }, ...months.map((m) => ({ value: m, label: formatMonth(m) }))]}
                  className="w-full sm:w-36"
                />
                <FilterSelect
                  label="Category"
                  value={search.category ?? ''}
                  onChange={(v) => set({ category: v || undefined })}
                  options={[{ value: '', label: 'Any category' }, ...categories.map((c) => ({ value: c, label: c }))]}
                  className="w-full sm:w-40"
                />
                <FilterSelect
                  label="Kind"
                  value={search.kind ?? ''}
                  onChange={(v) => set({ kind: (v || undefined) as TxnKind | undefined })}
                  options={[{ value: '', label: 'Any kind' }, ...Object.entries(KINDS).map(([value, label]) => ({ value, label }))]}
                  className="w-full sm:w-36"
                />
              </>
            )}
            {filtered && (
              <Button
                variant="ghost"
                size="sm"
                className="col-span-2 justify-self-start"
                onClick={() => navigate({ search: { view: search.view }, replace: true })}
              >
                <X />
                Clear filters
              </Button>
            )}
          </div>
        </div>
        <TabsContent value="unbilled" className="flex flex-col sm:min-h-0 sm:flex-1">
          <UnbilledList card={search.card} />
        </TabsContent>
        <TabsContent value="billed" className="flex flex-col gap-3 sm:min-h-0 sm:flex-1">
          {data && data.total > rows.length && (
            <p className="text-sm text-muted-foreground">
              Showing the newest {formatCount(rows.length)} of {formatCount(data.total)}. Pick a month or card to see the rest.
            </p>
          )}
          <DataTable
            label="Transactions"
            columns={columns}
            data={rows}
            getRowId={(t) => String(t.id)}
            loading={isPending}
            aria-busy={isFetching || undefined}
            pageSize={100}
            initialSorting={[{ id: 'date', desc: true }]}
            initialColumnVisibility={{ description: false, kind: false }}
            filter={search.q ?? ''}
            onFilterChange={(q) => set({ q: q || undefined })}
            filterPlaceholder="Search merchants…"
            empty={filtered ? 'No transactions match these filters.' : 'No transactions yet.'}
            onRowClick={(t) => navigate({ to: '/statements/$id', params: { id: t.statement_id } })}
          />
        </TabsContent>
      </Tabs>
    </Page>
  )
}
