import type * as React from 'react'
import { Tooltip, TooltipContent as TooltipContentPrimitive, TooltipShortcut, TooltipTrigger } from '@ui-sdk/react/tooltip'
import { transitions } from '@/lib/motion'
import { useTransition } from '@/lib/use-motion'
import { cnState } from '@/lib/utils'

/** A tooltip that opens at once, as the next one in a group does, gets `data-instant` and appears without moving. */
function TooltipContent({ className, ref, side = 'top', sideOffset = 6, ...props }: React.ComponentProps<typeof TooltipContentPrimitive>) {
  const motion = useTransition(transitions.popup, ref, { still: '[data-instant]' })
  return (
    <TooltipContentPrimitive
      ref={motion}
      side={side}
      sideOffset={sideOffset}
      className={cnState(
        'z-50 flex w-fit max-w-xs items-center gap-2 rounded-md bg-foreground px-2.5 py-1.5 text-xs font-medium text-balance text-background shadow-md origin-(--transform-origin) data-starting-style:scale-96 data-starting-style:opacity-0 data-starting-style:blur-[2px] data-ending-style:scale-96 data-ending-style:opacity-0 data-ending-style:blur-[2px]',
        className,
      )}
      {...props}
    />
  )
}

export { Tooltip, TooltipContent, TooltipShortcut, TooltipTrigger }
