import type * as React from 'react'
import {
  Popover,
  PopoverClose,
  PopoverContent as PopoverContentPrimitive,
  PopoverDescription as PopoverDescriptionPrimitive,
  PopoverTitle as PopoverTitlePrimitive,
  PopoverTrigger,
} from '@ui-sdk/react/popover'
import { renderElement, type RenderProp } from '@ui-sdk/react/primitive'
import { transitions } from '@/lib/motion'
import { useTransition } from '@/lib/use-motion'
import { cn, cnState } from '@/lib/utils'

function PopoverContent({ className, ref, side = 'bottom', align = 'center', sideOffset = 4, ...props }: React.ComponentProps<typeof PopoverContentPrimitive>) {
  const motion = useTransition(transitions.popup, ref)
  return (
    <PopoverContentPrimitive
      ref={motion}
      side={side}
      align={align}
      sideOffset={sideOffset}
      className={cnState(
        'z-50 flex w-72 flex-col gap-4 rounded-xl border border-border bg-popover p-4 text-sm text-popover-foreground shadow-md outline-hidden origin-(--transform-origin) data-starting-style:scale-96 data-starting-style:opacity-0 data-starting-style:blur-[2px] data-ending-style:scale-96 data-ending-style:opacity-0 data-ending-style:blur-[2px]',
        className,
      )}
      {...props}
    />
  )
}

function PopoverHeader({ className, render, ...props }: React.ComponentProps<'div'> & { render?: RenderProp }) {
  return renderElement('div', { ...props, 'data-slot': 'popover-header', className: cn('flex flex-col gap-1', className) }, render)
}

function PopoverTitle({ className, ...props }: React.ComponentProps<typeof PopoverTitlePrimitive>) {
  return <PopoverTitlePrimitive className={cnState('text-sm leading-none font-semibold tracking-tight', className)} {...props} />
}

function PopoverDescription({ className, ...props }: React.ComponentProps<typeof PopoverDescriptionPrimitive>) {
  return <PopoverDescriptionPrimitive className={cnState('text-sm text-muted-foreground', className)} {...props} />
}

export { Popover, PopoverClose, PopoverContent, PopoverDescription, PopoverHeader, PopoverTitle, PopoverTrigger }
