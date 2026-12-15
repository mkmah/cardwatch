import { CircleAlert, CircleCheck, CircleX } from 'lucide-react'
import type { CheckResult, DueState, Status } from '@/api/types'
import { Badge } from '@/components/ui/badge'
import { dueLabel } from '@/lib/dues'
import { cn } from '@/lib/utils'

export const statusText: Record<Status, string> = { pass: 'Passed', warn: 'Warning', fail: 'Failed' }

const tone: Record<Status, string> = {
  pass: 'text-[color-mix(in_oklab,var(--success)_80%,var(--foreground))] dark:text-success',
  warn: 'text-[color-mix(in_oklab,var(--warning)_70%,var(--foreground))] dark:text-warning',
  fail: 'text-[color-mix(in_oklab,var(--destructive)_80%,var(--foreground))] dark:text-destructive',
}

const bg: Record<Status, string> = {
  pass: 'bg-success/10 dark:bg-success/15',
  warn: 'bg-warning/12 dark:bg-warning/15',
  fail: 'bg-destructive/10 dark:bg-destructive/20',
}

export function StatusIcon({ status, className }: { status: Status; className?: string }) {
  const Icon = status === 'pass' ? CircleCheck : status === 'warn' ? CircleAlert : CircleX
  return <Icon aria-hidden="true" className={cn('size-4 shrink-0', tone[status], className)} />
}

/** The worst check of a statement, named in words so color is never the only cue. */
export function ChecksBadge({ checks, className }: { checks: CheckResult[]; className?: string }) {
  const failed = checks.filter((c) => c.status === 'fail').length
  const warned = checks.filter((c) => c.status === 'warn').length
  const status: Status = failed ? 'fail' : warned ? 'warn' : 'pass'
  const text = failed ? `${failed} failed` : warned ? `${warned} ${warned === 1 ? 'warning' : 'warnings'}` : `${checks.length} checks passed`
  return (
    <Badge variant="secondary" className={cn(bg[status], tone[status], className)}>
      <StatusIcon status={status} className="size-3" />
      {text}
    </Badge>
  )
}

export function StatusBadge({ status, className }: { status: Status; className?: string }) {
  return (
    <Badge variant="secondary" className={cn(bg[status], tone[status], className)}>
      <StatusIcon status={status} className="size-3" />
      {statusText[status]}
    </Badge>
  )
}

const dueTone: Record<DueState, Status | null> = { paid: 'pass', upcoming: null, due_soon: 'warn', due_tomorrow: 'warn', due_today: 'fail', overdue: 'fail' }

export function DueBadge({ state, className }: { state: DueState; className?: string }) {
  const t = dueTone[state]
  return (
    <Badge variant={t ? 'secondary' : 'outline'} className={cn(t && bg[t], t && tone[t], className)}>
      {dueLabel[state]}
    </Badge>
  )
}

export function statusTone(status: Status) {
  return tone[status]
}
