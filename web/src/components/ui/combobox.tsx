'use client'

import type * as React from 'react'
import {
  Combobox,
  ComboboxClear as ComboboxClearPrimitive,
  ComboboxContent as ComboboxContentPrimitive,
  ComboboxEmpty as ComboboxEmptyPrimitive,
  ComboboxGroup as ComboboxGroupPrimitive,
  ComboboxGroupLabel as ComboboxGroupLabelPrimitive,
  ComboboxInput as ComboboxInputPrimitive,
  ComboboxItem as ComboboxItemPrimitive,
  ComboboxItemIndicator,
  ComboboxItemText,
  ComboboxLabel as ComboboxLabelPrimitive,
  ComboboxList as ComboboxListPrimitive,
  ComboboxSeparator as ComboboxSeparatorPrimitive,
  ComboboxTrigger as ComboboxTriggerPrimitive,
} from '@ui-sdk/react/combobox'
import { transitions } from '@/lib/motion'
import { useTransition } from '@/lib/use-motion'
import { cn, cnState } from '@/lib/utils'

function ComboboxLabel({ className, ...props }: React.ComponentProps<typeof ComboboxLabelPrimitive>) {
  return <ComboboxLabelPrimitive className={cnState('text-sm leading-snug font-medium select-none data-disabled:opacity-50', className)} {...props} />
}

const iconButton =
  "absolute top-1/2 flex size-6 -translate-y-1/2 items-center justify-center rounded-sm text-muted-foreground outline-none transition-[color,background-color,box-shadow] not-data-disabled:hover:bg-accent not-data-disabled:hover:text-accent-foreground focus-visible:ring-2 focus-visible:ring-ring data-disabled:pointer-events-none data-disabled:opacity-50 [&_svg]:pointer-events-none [&_svg:not([class*='size-'])]:size-4"

function ComboboxTrigger({ className, children, ...props }: React.ComponentProps<typeof ComboboxTriggerPrimitive>) {
  return (
    <ComboboxTriggerPrimitive aria-label="Show options" className={cnState(cn(iconButton, 'right-1.5'), className)} {...props}>
      {children ?? <ChevronDownIcon className="in-data-open:rotate-180" />}
    </ComboboxTriggerPrimitive>
  )
}

function ComboboxClear({ className, children, ...props }: React.ComponentProps<typeof ComboboxClearPrimitive>) {
  return (
    <ComboboxClearPrimitive aria-label="Clear" className={cnState(cn(iconButton, 'right-8'), className)} {...props}>
      {children ?? <XIcon />}
    </ComboboxClearPrimitive>
  )
}

type ComboboxInputProps = React.ComponentProps<typeof ComboboxInputPrimitive> & {
  /** A chevron button inside the input's end that opens the list. On by default. */
  showTrigger?: boolean
  /** A button that clears the selection and the text, shown while either has a value. */
  showClear?: boolean
}

/**
 * Styled like Input. The trigger and clear buttons sit inside its end, so the list, which
 * anchors to the input, lines up with the whole field.
 */
function ComboboxInput({ className, showTrigger = true, showClear = false, ...props }: ComboboxInputProps) {
  return (
    <div data-slot="combobox-input-group" className="relative w-full">
      <ComboboxInputPrimitive
        className={cnState(
          cn(
            'h-9 w-full min-w-0 rounded-md border border-input bg-card px-3 py-1 text-base shadow-xs outline-none transition-[color,border-color,box-shadow] not-data-disabled:hover:border-[color-mix(in_oklab,var(--input),var(--foreground)_18%)] placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-[3px] focus-visible:ring-ring/20 data-disabled:cursor-not-allowed data-disabled:opacity-50 data-readonly:bg-muted/50 data-invalid:border-destructive data-invalid:ring-destructive/20 aria-invalid:border-destructive aria-invalid:ring-destructive/20 md:text-sm dark:bg-input/20',
            showTrigger && 'pr-9',
            showTrigger && showClear && 'pr-15',
          ),
          className,
        )}
        {...props}
      />
      {showClear && <ComboboxClear className={showTrigger ? undefined : 'right-1.5'} />}
      {showTrigger && <ComboboxTrigger />}
    </div>
  )
}

function ComboboxContent({ className, ref, sideOffset = 4, ...props }: React.ComponentProps<typeof ComboboxContentPrimitive>) {
  const motion = useTransition(transitions.popup, ref)
  return (
    <ComboboxContentPrimitive
      ref={motion}
      sideOffset={sideOffset}
      className={cnState(
        'z-50 flex max-h-[min(var(--available-height),24rem)] w-(--anchor-width) min-w-48 flex-col overflow-hidden rounded-xl border border-border bg-popover p-0 text-sm text-popover-foreground shadow-md outline-none origin-(--transform-origin) data-starting-style:scale-96 data-starting-style:opacity-0 data-starting-style:blur-[2px] data-ending-style:scale-96 data-ending-style:opacity-0 data-ending-style:blur-[2px]',
        className,
      )}
      {...props}
    />
  )
}

function ComboboxList({ className, ...props }: React.ComponentProps<typeof ComboboxListPrimitive>) {
  return <ComboboxListPrimitive className={cnState('min-h-0 flex-1 scroll-py-1 overflow-y-auto overscroll-contain p-1 empty:hidden', className)} {...props} />
}

function ComboboxEmpty({ className, ...props }: React.ComponentProps<typeof ComboboxEmptyPrimitive>) {
  return <ComboboxEmptyPrimitive className={cnState('px-2 py-6 text-center text-sm text-muted-foreground not-data-empty:not-data-loading:hidden', className)} {...props} />
}

function ComboboxGroup({ className, ...props }: React.ComponentProps<typeof ComboboxGroupPrimitive>) {
  return <ComboboxGroupPrimitive className={cnState('scroll-my-1', className)} {...props} />
}

function ComboboxGroupLabel({ className, ...props }: React.ComponentProps<typeof ComboboxGroupLabelPrimitive>) {
  return <ComboboxGroupLabelPrimitive className={cnState('px-2 pt-1.5 pb-1 text-xs font-medium text-muted-foreground', className)} {...props} />
}

/** The check shows on the selected item. Matched text is marked when the item renders `ComboboxItemText`. */
function ComboboxItem({ className, children, ...props }: Omit<React.ComponentProps<typeof ComboboxItemPrimitive>, 'children'> & { children?: React.ReactNode }) {
  return (
    <ComboboxItemPrimitive
      className={cnState(
        "relative flex w-full cursor-default items-center gap-2 rounded-md py-1.5 pr-8 pl-2 text-sm outline-hidden select-none data-highlighted:bg-accent data-highlighted:text-accent-foreground data-disabled:pointer-events-none data-disabled:opacity-50 [&_mark]:bg-transparent [&_mark]:font-semibold [&_mark]:text-foreground [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 [&_svg:not([class*='text-'])]:text-muted-foreground",
        className,
      )}
      {...props}
    >
      {children}
      <span className="absolute right-2 flex size-3.5 items-center justify-center">
        <ComboboxItemIndicator className="flex items-center justify-center *:text-foreground">
          <CheckIcon />
        </ComboboxItemIndicator>
      </span>
    </ComboboxItemPrimitive>
  )
}

function ComboboxSeparator({ className, ...props }: React.ComponentProps<typeof ComboboxSeparatorPrimitive>) {
  return <ComboboxSeparatorPrimitive className={cnState('pointer-events-none -mx-1 my-1 h-px bg-border', className)} {...props} />
}

/** Turns with its trigger's `data-open`. */
function ChevronDownIcon({ className }: { className?: string }) {
  const turn = useTransition<SVGSVGElement>(transitions.turn, undefined, { watch: '[data-slot=combobox-trigger]' })
  return (
    <svg ref={turn} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
      <path d="m6 9 6 6 6-6" />
    </svg>
  )
}

function XIcon() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M18 6 6 18M6 6l12 12" />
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
  Combobox,
  ComboboxClear,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxGroup,
  ComboboxGroupLabel,
  ComboboxInput,
  ComboboxItem,
  ComboboxItemText,
  ComboboxLabel,
  ComboboxList,
  ComboboxSeparator,
  ComboboxTrigger,
  type ComboboxInputProps,
}
