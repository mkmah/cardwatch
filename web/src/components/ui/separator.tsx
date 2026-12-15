'use client'

import type * as React from 'react'
import { Separator as SeparatorPrimitive } from '@ui-sdk/react/separator'
import { cnState } from '@/lib/utils'

/** Decorative by default, like shadcn's. Pass `decorative={false}` when the line divides content a screen reader should hear as separate. */
function Separator({ className, decorative = true, ...props }: React.ComponentProps<typeof SeparatorPrimitive>) {
  return (
    <SeparatorPrimitive
      decorative={decorative}
      className={cnState(
        'shrink-0 bg-border data-[orientation=horizontal]:h-px data-[orientation=horizontal]:w-full data-[orientation=vertical]:w-px data-[orientation=vertical]:self-stretch',
        className,
      )}
      {...props}
    />
  )
}

export { Separator }
