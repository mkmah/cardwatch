import { Check } from 'lucide-react'
import { useMarkPaid } from '@/api/queries'
import type { StatementSummary } from '@/api/types'
import { Button } from '@/components/ui/button'
import { toast } from '@/components/ui/toast'
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip'
import { formatDate } from '@/lib/dates'
import { formatINR } from '@/lib/money'
import { cn } from '@/lib/utils'

/**
 * Paid or not, for one statement. Marking it paid updates every view at once. `compact` shows a
 * small check button with a tooltip, for dense lists.
 */
export function PaidButton({ statement, compact = false, className }: { statement: StatementSummary; compact?: boolean; className?: string }) {
  const markPaid = useMarkPaid()
  if (statement.paid_on) {
    return (
      <span className={cn('inline-flex h-8 items-center gap-1.5 text-[13px] text-muted-foreground', className)}>
        <Check aria-hidden="true" className="size-4 text-success" />
        Paid {formatDate(statement.paid_on)}
      </span>
    )
  }
  const mark = () =>
    markPaid.mutate(
      { id: statement.id },
      {
        onSuccess: () => toast.success(`Marked ${formatINR(statement.total_due)} paid`),
        onError: (error) => toast.error('Could not mark it paid', { description: error.message }),
      },
    )
  if (compact) {
    const label = `Mark ${formatINR(statement.total_due)} paid`
    return (
      <Tooltip type="label">
        <TooltipTrigger
          render={<Button variant="ghost" size="icon-sm" className={cn('text-muted-foreground hover:text-success', className)} disabled={markPaid.isPending} />}
          onClick={mark}
        >
          <Check />
        </TooltipTrigger>
        <TooltipContent>{label}</TooltipContent>
      </Tooltip>
    )
  }
  return (
    <Button variant="outline" size="sm" className={className} disabled={markPaid.isPending} onClick={mark}>
      Mark paid
    </Button>
  )
}
