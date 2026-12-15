'use client'

import * as React from 'react'
import {
  columnFilteringFeature,
  columnVisibilityFeature,
  createColumnHelper,
  createFilteredRowModel,
  createPaginatedRowModel,
  createSortedRowModel,
  filterFn_includesString,
  globalFilteringFeature,
  rowPaginationFeature,
  rowSortingFeature,
  sortFn_alphanumeric,
  sortFn_basic,
  sortFn_datetime,
  sortFn_text,
  tableFeatures,
  useTable,
  type Column,
  type ColumnDef,
  type Header,
  type ReactTable,
  type SortingState,
  type ColumnVisibilityState,
  type RowData,
} from '@tanstack/react-table'
import { renderElement, type RenderProp } from '@ui-sdk/react/primitive'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Menu, MenuCheckboxItem, MenuContent, MenuGroup, MenuGroupLabel, MenuTrigger } from '@/components/ui/menu'
import { Skeleton } from '@/components/ui/skeleton'
import { cn } from '@/lib/utils'

// --- Markup -----------------------------------------------------------------------------------
// Styled table elements. `DataTable` below builds on them; use them alone for a static table.

type Part<T extends keyof React.JSX.IntrinsicElements> = React.ComponentProps<T> & { render?: RenderProp }

/** `numeric` right-aligns a column with tabular figures, so amounts line up by their digits. */
type CellProps<T extends 'th' | 'td'> = Part<T> & { numeric?: boolean }

/** The table inside its scroll container. The header row sticks to the container's top. */
function Table({ className, render, ...props }: Part<'table'>) {
  return (
    <div data-slot="table-container" className="relative w-full overflow-auto">
      {renderElement('table', { ...props, 'data-slot': 'table', className: cn('w-full caption-bottom border-separate border-spacing-0 text-sm', className) }, render)}
    </div>
  )
}

function TableHeader({ className, render, ...props }: Part<'thead'>) {
  return renderElement('thead', { ...props, 'data-slot': 'table-header', className: cn('[&_th]:sticky [&_th]:top-0 [&_th]:z-10', className) }, render)
}

function TableBody({ className, render, ...props }: Part<'tbody'>) {
  return renderElement('tbody', { ...props, 'data-slot': 'table-body', className: cn('[&_tr:last-child>td]:border-b-0', className) }, render)
}

function TableFooter({ className, render, ...props }: Part<'tfoot'>) {
  return renderElement('tfoot', { ...props, 'data-slot': 'table-footer', className: cn('bg-muted/50 font-medium [&_td]:border-t [&_td]:border-b-0', className) }, render)
}

function TableRow({ className, render, ...props }: Part<'tr'>) {
  return renderElement(
    'tr',
    {
      ...props,
      'data-slot': 'table-row',
      className: cn(
        'transition-[background-color] hover:bg-muted/40 data-clickable:cursor-pointer data-clickable:outline-none data-clickable:focus-visible:bg-muted/60 data-clickable:focus-visible:[&>td:first-child]:shadow-[inset_2px_0_0_0_var(--ring)]',
        className,
      ),
    },
    render,
  )
}

function TableHead({ className, render, numeric, ...props }: CellProps<'th'>) {
  return renderElement(
    'th',
    {
      scope: 'col',
      ...props,
      'data-slot': 'table-head',
      'data-numeric': numeric || undefined,
      className: cn(
        'h-10 border-b border-border bg-card px-3 text-left align-middle text-xs font-medium whitespace-nowrap text-muted-foreground data-numeric:text-right [&:has([role=checkbox])]:pr-0',
        className,
      ),
    },
    render,
  )
}

function TableCell({ className, render, numeric, ...props }: CellProps<'td'>) {
  return renderElement(
    'td',
    {
      ...props,
      'data-slot': 'table-cell',
      'data-numeric': numeric || undefined,
      className: cn('border-b border-border px-3 py-2.5 align-middle whitespace-nowrap data-numeric:text-right data-numeric:tabular-nums', className),
    },
    render,
  )
}

function TableCaption({ className, render, ...props }: Part<'caption'>) {
  return renderElement('caption', { ...props, 'data-slot': 'table-caption', className: cn('mt-3 text-sm text-muted-foreground', className) }, render)
}

// --- Data table -------------------------------------------------------------------------------

/** What a column tells the data table beyond TanStack Table's own options. */
export interface DataTableColumnMeta {
  /** Right-aligns the column, header included, with tabular figures. */
  numeric?: boolean
  /** The column's name in the Columns menu, when its header isn't a string. */
  label?: string
}

/** The TanStack Table features a data table registers: sorting, a global filter, column visibility and pagination. */
export const dataTableFeatures = tableFeatures({
  rowSortingFeature,
  sortedRowModel: createSortedRowModel(),
  sortFns: { alphanumeric: sortFn_alphanumeric, basic: sortFn_basic, datetime: sortFn_datetime, text: sortFn_text },
  columnFilteringFeature,
  globalFilteringFeature,
  filteredRowModel: createFilteredRowModel(),
  filterFns: { includesString: filterFn_includesString },
  columnVisibilityFeature,
  rowPaginationFeature,
  paginatedRowModel: createPaginatedRowModel(),
  columnMeta: {} as DataTableColumnMeta,
})

export type DataTableFeatures = typeof dataTableFeatures
// eslint-disable-next-line @typescript-eslint/no-explicit-any -- columns of one table hold different value types
export type DataTableColumn<TData extends RowData> = ColumnDef<DataTableFeatures, TData, any>

/** A typed column helper for a data table's rows: `const col = createDataTableColumns<Payment>()`. */
export function createDataTableColumns<TData extends RowData>() {
  return createColumnHelper<DataTableFeatures, TData>()
}

export interface DataTableProps<TData extends RowData> extends Omit<React.ComponentProps<'div'>, 'children'> {
  columns: DataTableColumn<TData>[]
  data: TData[]
  /** Names the table for assistive tech, and the filter field after it. */
  label: string
  /** A stable id per row. Defaults to the row's index. */
  getRowId?: (row: TData, index: number) => string
  /** Shows skeleton rows and marks the table busy. */
  loading?: boolean
  /** What the body shows when no row matches. */
  empty?: React.ReactNode
  /** Makes rows activatable by click, Enter or Space. Arrow keys move between them. */
  onRowClick?: (row: TData) => void
  /** Rows per page. */
  pageSize?: number
  filterPlaceholder?: string
  initialSorting?: SortingState
  initialColumnVisibility?: ColumnVisibilityState
  /** Extra controls at the end of the toolbar, like an Export button. */
  actions?: React.ReactNode
  /** The filter text, when the caller holds it (in the URL, say). Pair with `onFilterChange`. */
  filter?: string
  onFilterChange?: (filter: string) => void
}

const pageText = (start: number, end: number, total: number) => (total === 0 ? 'No rows' : `${start}–${end} of ${total}`)

/**
 * A data table on TanStack Table: sortable headers, a global filter, a Columns menu, pagination and
 * activatable rows. Give the root a height or max height and the body scrolls under a sticky header.
 */
function DataTable<TData extends RowData>({
  columns,
  data,
  label,
  getRowId,
  loading = false,
  empty = 'No results.',
  onRowClick,
  pageSize = 10,
  filterPlaceholder = 'Filter…',
  initialSorting = [],
  initialColumnVisibility = {},
  actions,
  filter,
  onFilterChange,
  className,
  ...props
}: DataTableProps<TData>) {
  const table = useTable({
    features: dataTableFeatures,
    columns,
    data,
    getRowId,
    globalFilterFn: 'includesString',
    ...(filter === undefined
      ? {}
      : {
          state: { globalFilter: filter },
          onGlobalFilterChange: (updater: unknown) => onFilterChange?.(String(typeof updater === 'function' ? (updater as (old: string) => unknown)(filter) : (updater ?? ''))),
        }),
    initialState: { sorting: initialSorting, columnVisibility: initialColumnVisibility, pagination: { pageIndex: 0, pageSize } },
  })
  const { pagination, globalFilter } = table.state
  const rows = table.getRowModel().rows
  const visibleColumns = table.getVisibleLeafColumns()
  const hideable = table.getAllLeafColumns().filter((column) => column.getCanHide())
  const total = table.getFilteredRowModel().rows.length
  const start = pagination.pageIndex * pagination.pageSize

  // One row takes Tab at a time, as in a grid; the arrow keys move it.
  const body = React.useRef<HTMLTableSectionElement>(null)
  const [active, setActive] = React.useState(0)
  const current = Math.min(active, Math.max(rows.length - 1, 0))
  const moveTo = (index: number) => {
    const next = Math.max(0, Math.min(index, rows.length - 1))
    setActive(next)
    body.current?.querySelectorAll<HTMLElement>('[data-slot=table-row]')[next]?.focus()
  }
  const onKeyDown = (event: React.KeyboardEvent, index: number, row: TData) => {
    const keys: Record<string, () => void> = {
      ArrowDown: () => moveTo(index + 1),
      ArrowUp: () => moveTo(index - 1),
      Home: () => moveTo(0),
      End: () => moveTo(rows.length - 1),
      Enter: () => onRowClick?.(row),
      ' ': () => onRowClick?.(row),
    }
    const run = keys[event.key]
    if (!run || event.target !== event.currentTarget) return
    event.preventDefault()
    run()
  }

  return (
    <div data-slot="data-table" className={cn('flex min-h-0 flex-col gap-3', className)} {...props}>
      <div data-slot="data-table-toolbar" className="flex flex-wrap items-center gap-2">
        <Input
          type="search"
          aria-label={`Filter ${label}`}
          placeholder={filterPlaceholder}
          value={String(globalFilter ?? '')}
          onValueChange={(value) => table.setGlobalFilter(value)}
          className="h-8 w-full sm:max-w-64"
        />
        <div className="ml-auto flex items-center gap-2">
          {actions}
          {hideable.length > 0 && (
            <Menu>
              <MenuTrigger render={<Button variant="outline" size="sm" />}>
                <ColumnsIcon />
                Columns
              </MenuTrigger>
              <MenuContent align="end" className="w-44">
                <MenuGroup>
                  <MenuGroupLabel>Show columns</MenuGroupLabel>
                  {hideable.map((column) => (
                    <MenuCheckboxItem key={column.id} value={column.id} checked={column.getIsVisible()} onCheckedChange={(on) => column.toggleVisibility(on)} closeOnSelect={false}>
                      {columnLabel(column)}
                    </MenuCheckboxItem>
                  ))}
                </MenuGroup>
              </MenuContent>
            </Menu>
          )}
        </div>
      </div>

      <div data-slot="data-table-frame" className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-xl border border-border bg-card shadow-xs [&>[data-slot=table-container]]:flex-1">
        <Table aria-label={label} aria-busy={loading || undefined} aria-rowcount={loading ? undefined : total + 1}>
          <TableHeader>
            {table.getHeaderGroups().map((group) => (
              <TableRow key={group.id} className="hover:bg-transparent">
                {group.headers.map((header) => (
                  <SortableHead key={header.id} header={header} table={table} />
                ))}
              </TableRow>
            ))}
          </TableHeader>
          <TableBody ref={body}>
            {loading ? (
              Array.from({ length: Math.min(pagination.pageSize, 5) }, (_, i) => (
                <TableRow key={i} className="hover:bg-transparent">
                  {visibleColumns.map((column) => (
                    <TableCell key={column.id} numeric={column.columnDef.meta?.numeric}>
                      <Skeleton className={cn('h-4', column.columnDef.meta?.numeric ? 'ml-auto w-16' : 'w-3/4')} />
                    </TableCell>
                  ))}
                </TableRow>
              ))
            ) : rows.length === 0 ? (
              <TableRow className="hover:bg-transparent">
                <TableCell colSpan={visibleColumns.length} data-slot="table-empty" className="h-28 text-center text-muted-foreground">
                  {empty}
                </TableCell>
              </TableRow>
            ) : (
              rows.map((row, index) => (
                <TableRow
                  key={row.id}
                  aria-rowindex={start + index + 2}
                  data-clickable={onRowClick ? '' : undefined}
                  tabIndex={onRowClick ? (index === current ? 0 : -1) : undefined}
                  onClick={onRowClick && (() => (setActive(index), onRowClick(row.original)))}
                  onKeyDown={onRowClick && ((event) => onKeyDown(event, index, row.original))}
                >
                  {row.getVisibleCells().map((cell) => (
                    <TableCell key={cell.id} numeric={cell.column.columnDef.meta?.numeric}>
                      <table.FlexRender cell={cell} />
                    </TableCell>
                  ))}
                </TableRow>
              ))
            )}
          </TableBody>
        </Table>
      </div>

      <div data-slot="data-table-pagination" className="flex items-center justify-between gap-2 text-sm text-muted-foreground">
        <p aria-live="polite" className="tabular-nums">
          {loading ? 'Loading…' : pageText(start + 1, start + rows.length, total)}
        </p>
        <div className="flex items-center gap-2">
          <span className="tabular-nums">
            Page {table.getPageCount() === 0 ? 0 : pagination.pageIndex + 1} of {table.getPageCount()}
          </span>
          <Button variant="outline" size="icon-sm" aria-label="Previous page" disabled={!table.getCanPreviousPage()} onClick={() => table.previousPage()}>
            <ChevronIcon className="rotate-180" />
          </Button>
          <Button variant="outline" size="icon-sm" aria-label="Next page" disabled={!table.getCanNextPage()} onClick={() => table.nextPage()}>
            <ChevronIcon />
          </Button>
        </div>
      </div>
    </div>
  )
}

function columnLabel<TData extends RowData>(column: Column<DataTableFeatures, TData>): string {
  const header = column.columnDef.header
  return column.columnDef.meta?.label ?? (typeof header === 'string' ? header : column.id)
}

const sortNames = { asc: 'ascending', desc: 'descending' } as const

function SortableHead<TData extends RowData>({ header, table }: { header: Header<DataTableFeatures, TData>; table: ReactTable<DataTableFeatures, TData> }) {
  const { column } = header
  const numeric = column.columnDef.meta?.numeric
  const sorted = column.getIsSorted()
  const content = header.isPlaceholder ? null : <table.FlexRender header={header} />
  return (
    <TableHead numeric={numeric} colSpan={header.colSpan} aria-sort={sorted ? sortNames[sorted] : undefined}>
      {column.getCanSort() && !header.isPlaceholder ? (
        <button
          type="button"
          onClick={column.getToggleSortingHandler()}
          data-sorted={sorted || undefined}
          className={cn(
            '-mx-1.5 inline-flex items-center gap-1 rounded-sm px-1.5 py-1 font-medium outline-none transition-[color,box-shadow] hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring data-sorted:text-foreground',
            numeric && 'flex-row-reverse',
          )}
        >
          {content}
          <SortIcon direction={sorted} />
        </button>
      ) : (
        content
      )}
    </TableHead>
  )
}

const svg = { viewBox: '0 0 24 24', fill: 'none', stroke: 'currentColor', strokeWidth: 2, strokeLinecap: 'round', strokeLinejoin: 'round', 'aria-hidden': true } as const

function SortIcon({ direction }: { direction: false | 'asc' | 'desc' }) {
  return (
    <svg {...svg} className={cn('size-3.5', !direction && 'opacity-40')}>
      {direction === 'asc' ? <path d="m18 15-6-6-6 6" /> : direction === 'desc' ? <path d="m6 9 6 6 6-6" /> : <path d="m7 15 5 5 5-5M7 9l5-5 5 5" />}
    </svg>
  )
}

function ChevronIcon({ className }: { className?: string }) {
  return (
    <svg {...svg} className={className}>
      <path d="m9 18 6-6-6-6" />
    </svg>
  )
}

function ColumnsIcon() {
  return (
    <svg {...svg}>
      <rect width="18" height="18" x="3" y="3" rx="2" />
      <path d="M9 3v18M15 3v18" />
    </svg>
  )
}

export { DataTable, Table, TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow }
