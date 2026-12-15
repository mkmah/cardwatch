import type * as React from 'react'
import { useQueryErrorResetBoundary } from '@tanstack/react-query'
import { useRouter, type ErrorComponentProps } from '@tanstack/react-router'
import { RotateCw } from 'lucide-react'
import { ApiError } from '@/api/client'
import { Button } from '@/components/ui/button'
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { cn } from '@/lib/utils'

export function Page({
  title,
  description,
  actions,
  fill = false,
  children,
}: {
  title: string
  description?: React.ReactNode
  actions?: React.ReactNode
  /** Take exactly the height under the top bar from the sm breakpoint, so only an inner region scrolls. */
  fill?: boolean
  children: React.ReactNode
}) {
  return (
    <div
      className={cn(
        'mx-auto flex w-full max-w-6xl flex-col gap-6 px-4 pt-5 pb-16 sm:px-6 lg:px-8',
        fill && 'sm:min-h-0 sm:flex-1 sm:gap-4 sm:overflow-hidden sm:pb-6',
      )}
    >
      <header className="flex shrink-0 flex-wrap items-end justify-between gap-x-4 gap-y-3">
        <div className="min-w-0">
          <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
          {description && <p className="mt-1 text-sm text-muted-foreground">{description}</p>}
        </div>
        {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
      </header>
      {children}
    </div>
  )
}

export function Section({
  title,
  description,
  action,
  children,
  className,
  contentClassName,
}: {
  title: React.ReactNode
  description?: React.ReactNode
  action?: React.ReactNode
  children: React.ReactNode
  className?: string
  contentClassName?: string
}) {
  return (
    <Card size="sm" className={cn('min-w-0', className)} render={<section />}>
      <CardHeader>
        <CardTitle render={<h2 />} className="text-sm font-medium">
          {title}
        </CardTitle>
        {description && <CardDescription className="text-xs">{description}</CardDescription>}
        {action && <CardAction>{action}</CardAction>}
      </CardHeader>
      <CardContent className={contentClassName}>{children}</CardContent>
    </Card>
  )
}

export function EmptyState({
  title,
  children,
  action,
  className,
}: {
  title: string
  children?: React.ReactNode
  action?: React.ReactNode
  className?: string
}) {
  return (
    <div className={cn('flex flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-border px-6 py-12 text-center', className)}>
      <p className="font-medium">{title}</p>
      {children && <p className="max-w-sm text-sm text-muted-foreground">{children}</p>}
      {action && <div className="mt-2">{action}</div>}
    </div>
  )
}

function describe(error: unknown): { title: string; body: string } {
  if (error instanceof ApiError) {
    if (error.code === 'unreachable') return { title: 'cardwatch is not answering', body: 'Start cardwatch on this Mac, then try again.' }
    if (error.code === 'not_cardwatch')
      return { title: 'cardwatch is not answering', body: 'Something else answered instead. Open the dashboard from cardwatch itself, at 127.0.0.1:7733.' }
    if (error.status === 404) return { title: 'Not found', body: error.message }
    return { title: 'The server returned an error', body: `${error.message} (${error.code})` }
  }
  return { title: 'Something went wrong', body: error instanceof Error ? error.message : String(error) }
}

/** A route's error state. Retrying resets the failed queries and reloads the route. */
export function RouteError({ error, title }: ErrorComponentProps & { title: string }) {
  const router = useRouter()
  const { reset } = useQueryErrorResetBoundary()
  const { title: heading, body } = describe(error)
  return (
    <Page title={title}>
      <div role="alert" className="flex flex-col items-start gap-3 rounded-2xl border border-destructive/30 bg-destructive/5 p-6">
        <div>
          <p className="font-medium">{heading}</p>
          <p className="mt-1 text-sm text-muted-foreground">{body}</p>
        </div>
        <Button
          variant="outline"
          size="sm"
          onClick={() => {
            reset()
            void router.invalidate()
          }}
        >
          <RotateCw />
          Try again
        </Button>
      </div>
    </Page>
  )
}

export function routeError(title: string) {
  return function Error(props: ErrorComponentProps) {
    return <RouteError {...props} title={title} />
  }
}

type Block = 'stats' | 'chart' | 'tiles' | 'list' | 'table'

const blockShape: Record<Block, React.ReactNode> = {
  stats: (
    <div className="grid grid-cols-2 gap-3 sm:grid-cols-3">
      {[0, 1, 2].map((i) => (
        <Skeleton key={i} className="h-20 rounded-xl" />
      ))}
    </div>
  ),
  chart: <Skeleton className="h-72 rounded-2xl" />,
  tiles: (
    <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3">
      {[0, 1, 2, 3, 4, 5].map((i) => (
        <Skeleton key={i} className="h-40 rounded-2xl" />
      ))}
    </div>
  ),
  list: (
    <div className="flex flex-col gap-2">
      {[0, 1, 2, 3].map((i) => (
        <Skeleton key={i} className="h-10 rounded-lg" />
      ))}
    </div>
  ),
  table: <Skeleton className="h-96 rounded-2xl" />,
}

/** A route's loading state, shaped like the page it stands in for. */
export function routePending(title: string, blocks: Block[]) {
  return function Pending() {
    return (
      <Page title={title}>
        <div aria-busy="true" aria-label={`Loading ${title}`} className="flex flex-col gap-6">
          {blocks.map((b, i) => (
            <div key={i}>{blockShape[b]}</div>
          ))}
        </div>
      </Page>
    )
  }
}

/** A labelled figure: the small caption above a number. */
export function Stat({ label, children, hint, className }: { label: React.ReactNode; children: React.ReactNode; hint?: React.ReactNode; className?: string }) {
  return (
    <div className={cn('flex min-w-0 flex-col gap-1 rounded-xl border border-border bg-card p-4 shadow-xs', className)}>
      <span className="text-xs text-muted-foreground">{label}</span>
      <span className="text-lg font-semibold tracking-tight">{children}</span>
      {hint && <span className="text-xs text-muted-foreground">{hint}</span>}
    </div>
  )
}
