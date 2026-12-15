import type { Paise } from '@/api/types'
import { formatINR, formatINRWhole, splitINR } from '@/lib/money'
import { cn } from '@/lib/utils'

interface MoneyProps {
  value: Paise
  /** `hero` sets the paise smaller and quieter; `whole` drops them. */
  variant?: 'exact' | 'hero' | 'whole'
  /** Prefixes + for credits. */
  signed?: boolean
  className?: string
}

/** An amount in Indian rupees with tabular figures, so columns of money line up. */
export function Money({ value, variant = 'exact', signed = false, className }: MoneyProps) {
  const sign = signed && value > 0 ? '+' : ''
  if (variant === 'hero') {
    const { rupees, paise } = splitINR(value)
    return (
      <span className={cn('tabular-nums', className)}>
        {sign}
        {rupees}
        <span className="text-[0.55em] font-medium text-muted-foreground">{paise}</span>
      </span>
    )
  }
  return (
    <span className={cn('tabular-nums whitespace-nowrap', className)}>
      {sign}
      {variant === 'whole' ? formatINRWhole(value) : formatINR(value)}
    </span>
  )
}
