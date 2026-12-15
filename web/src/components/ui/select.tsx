import type * as React from 'react'
import {
  Select,
  SelectContent as SelectContentPrimitive,
  SelectGroup as SelectGroupPrimitive,
  SelectGroupLabel as SelectGroupLabelPrimitive,
  SelectItem as SelectItemPrimitive,
  SelectItemIndicator,
  SelectItemText,
  SelectLabel as SelectLabelPrimitive,
  SelectSeparator as SelectSeparatorPrimitive,
  SelectTrigger as SelectTriggerPrimitive,
  SelectValue as SelectValuePrimitive,
} from '@ui-sdk/react/select'
import { transitions } from '@/lib/motion'
import { useTransition } from '@/lib/use-motion'
import { cnState } from '@/lib/utils'

function SelectLabel({ className, ...props }: React.ComponentProps<typeof SelectLabelPrimitive>) {
  return <SelectLabelPrimitive className={cnState('text-sm leading-snug font-medium select-none data-disabled:opacity-50', className)} {...props} />
}

type SelectTriggerProps = Omit<React.ComponentProps<typeof SelectTriggerPrimitive>, 'children'> & { children?: React.ReactNode; size?: 'default' | 'sm' }

/** Styled like Input, with a chevron that turns while the list is open. */
function SelectTrigger({ className, size = 'default', children, ...props }: SelectTriggerProps) {
  return (
    <SelectTriggerPrimitive
      data-size={size}
      className={cnState(
        "flex w-fit min-w-36 items-center justify-between gap-2 rounded-md border border-input bg-card px-3 text-sm whitespace-nowrap shadow-xs outline-none select-none transition-[color,border-color,box-shadow] data-[size=default]:h-9 data-[size=sm]:h-8 not-data-disabled:hover:border-[color-mix(in_oklab,var(--input),var(--foreground)_18%)] focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/20 data-open:border-ring data-placeholder:text-muted-foreground data-disabled:cursor-not-allowed data-disabled:opacity-50 data-readonly:bg-muted/50 data-invalid:border-destructive data-invalid:ring-destructive/20 aria-invalid:border-destructive aria-invalid:ring-destructive/20 dark:bg-input/20 *:data-[slot=select-value]:line-clamp-1 *:data-[slot=select-value]:flex *:data-[slot=select-value]:items-center *:data-[slot=select-value]:gap-2 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    >
      {children}
      <ChevronDownIcon className="text-muted-foreground in-data-open:rotate-180" />
    </SelectTriggerPrimitive>
  )
}

function SelectValue({ className, ...props }: React.ComponentProps<typeof SelectValuePrimitive>) {
  return <SelectValuePrimitive className={cnState('truncate', className)} {...props} />
}

/** At least as wide as the trigger, and never taller than the room below or above it. */
function SelectContent({ className, ref, sideOffset = 4, ...props }: React.ComponentProps<typeof SelectContentPrimitive>) {
  const motion = useTransition(transitions.popup, ref)
  return (
    <SelectContentPrimitive
      ref={motion}
      sideOffset={sideOffset}
      className={cnState(
        'z-50 max-h-[min(var(--available-height),24rem)] min-w-(--anchor-width) overflow-x-hidden overflow-y-auto rounded-xl border border-border bg-popover p-1 text-sm text-popover-foreground shadow-md outline-none scroll-py-1 origin-(--transform-origin) data-starting-style:scale-96 data-starting-style:opacity-0 data-starting-style:blur-[2px] data-ending-style:scale-96 data-ending-style:opacity-0 data-ending-style:blur-[2px]',
        className,
      )}
      {...props}
    />
  )
}

function SelectGroup({ className, ...props }: React.ComponentProps<typeof SelectGroupPrimitive>) {
  return <SelectGroupPrimitive className={cnState('scroll-my-1', className)} {...props} />
}

function SelectGroupLabel({ className, ...props }: React.ComponentProps<typeof SelectGroupLabelPrimitive>) {
  return <SelectGroupLabelPrimitive className={cnState('px-2 pt-1.5 pb-1 text-xs font-medium text-muted-foreground', className)} {...props} />
}

/** The check shows on the selected item. Text that isn't wrapped goes in `SelectItemText`, so it truncates. */
function SelectItem({ className, children, ...props }: Omit<React.ComponentProps<typeof SelectItemPrimitive>, 'children'> & { children?: React.ReactNode }) {
  return (
    <SelectItemPrimitive
      className={cnState(
        "relative flex w-full cursor-default items-center gap-2 rounded-md py-1.5 pr-8 pl-2 text-sm outline-hidden select-none data-highlighted:bg-accent data-highlighted:text-accent-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 [&_svg:not([class*='text-'])]:text-muted-foreground",
        className,
      )}
      {...props}
    >
      {children}
      <span className="absolute right-2 flex size-3.5 items-center justify-center">
        <SelectItemIndicator className="flex items-center justify-center *:text-foreground">
          <CheckIcon />
        </SelectItemIndicator>
      </span>
    </SelectItemPrimitive>
  )
}

function SelectSeparator({ className, ...props }: React.ComponentProps<typeof SelectSeparatorPrimitive>) {
  return <SelectSeparatorPrimitive className={cnState('pointer-events-none -mx-1 my-1 h-px bg-border', className)} {...props} />
}

/** Turns with its trigger's `data-open`. */
function ChevronDownIcon({ className }: { className?: string }) {
  const turn = useTransition<SVGSVGElement>(transitions.turn, undefined, { watch: '[data-slot=select-trigger]' })
  return (
    <svg ref={turn} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
      <path d="m6 9 6 6 6-6" />
    </svg>
  )
}

function CheckIcon() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M20 6 9 17l-5-5" />
    </svg>
  )
}

export {
  Select,
  SelectContent,
  SelectGroup,
  SelectGroupLabel,
  SelectItem,
  SelectItemText,
  SelectLabel,
  SelectSeparator,
  SelectTrigger,
  SelectValue,
  type SelectTriggerProps,
}
