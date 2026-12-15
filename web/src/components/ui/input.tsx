import type * as React from 'react'
import { Input as InputPrimitive } from '@ui-sdk/react/input'
import { cnState } from '@/lib/utils'

function Input({ className, ...props }: React.ComponentProps<typeof InputPrimitive>) {
  return (
    <InputPrimitive
      className={cnState(
        'h-9 w-full min-w-0 rounded-md border border-input bg-card px-3 py-1 text-base shadow-xs outline-none transition-[color,border-color,box-shadow] not-data-disabled:hover:border-[color-mix(in_oklab,var(--input),var(--foreground)_18%)] selection:bg-glow/20 selection:text-foreground file:inline-flex file:h-7 file:border-0 file:bg-transparent file:text-sm file:font-medium file:text-foreground placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/20 data-disabled:cursor-not-allowed data-disabled:opacity-50 data-readonly:bg-muted/50 data-invalid:border-destructive data-invalid:ring-destructive/20 aria-invalid:border-destructive aria-invalid:ring-destructive/20 md:text-sm dark:bg-input/20 dark:data-invalid:ring-destructive/40',
        className,
      )}
      {...props}
    />
  )
}

export { Input }
