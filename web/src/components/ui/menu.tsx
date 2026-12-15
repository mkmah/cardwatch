'use client'

import type * as React from 'react'
import {
  Menu,
  MenuCheckboxItem as MenuCheckboxItemPrimitive,
  MenuContent as MenuContentPrimitive,
  MenuContextTrigger,
  MenuGroup,
  MenuGroupLabel as MenuGroupLabelPrimitive,
  MenuItem as MenuItemPrimitive,
  MenuItemIcon,
  MenuItemIndicator,
  MenuRadioGroup,
  MenuRadioItem as MenuRadioItemPrimitive,
  MenuSeparator as MenuSeparatorPrimitive,
  MenuShortcut as MenuShortcutPrimitive,
  MenuSub,
  MenuSubContent as MenuSubContentPrimitive,
  MenuSubTrigger as MenuSubTriggerPrimitive,
  MenuTrigger,
} from '@ui-sdk/react/menu'
import { transitions } from '@/lib/motion'
import { useTransition } from '@/lib/use-motion'
import { cnState } from '@/lib/utils'

// ui-sdk leaves menu popups unstyled (no UA popover reset), so the surface sets its own border, padding and background.
const surface =
  'z-50 min-w-40 overflow-x-hidden overflow-y-auto rounded-xl border border-border bg-popover p-1 text-sm text-popover-foreground shadow-md outline-hidden max-h-(--available-height) origin-(--transform-origin) data-starting-style:scale-96 data-starting-style:opacity-0 data-starting-style:blur-[2px] data-ending-style:scale-96 data-ending-style:opacity-0 data-ending-style:blur-[2px]'

// Every row: the highlight follows the pointer and the arrow keys, disabled rows stay focusable but dim,
// and the shortcut ui-sdk renders from `shortcut` sits at the end.
const row =
  "relative flex cursor-default items-center gap-2 rounded-md px-2 py-1.5 outline-hidden select-none data-highlighted:bg-accent data-highlighted:text-accent-foreground data-disabled:pointer-events-none data-disabled:opacity-50 data-pending:cursor-progress [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 [&_svg:not([class*='text-'])]:text-muted-foreground [&>[data-slot=menu-shortcut]]:ml-auto [&>[data-slot=menu-shortcut]]:pl-4 [&>[data-slot=menu-shortcut]]:text-xs [&>[data-slot=menu-shortcut]]:tracking-widest [&>[data-slot=menu-shortcut]]:text-muted-foreground"

function MenuContent({ className, ref, sideOffset = 4, align = 'start', ...props }: React.ComponentProps<typeof MenuContentPrimitive>) {
  const motion = useTransition(transitions.popup, ref)
  return <MenuContentPrimitive ref={motion} sideOffset={sideOffset} align={align} className={cnState(surface, className)} {...props} />
}

function MenuSubContent({ className, ref, ...props }: React.ComponentProps<typeof MenuSubContentPrimitive>) {
  const motion = useTransition(transitions.popup, ref)
  return <MenuSubContentPrimitive ref={motion} className={cnState(surface, className)} {...props} />
}

/** An action. `destructive` colors it as dangerous, `shortcut` shows the platform's key hint. */
function MenuItem({ className, ...props }: React.ComponentProps<typeof MenuItemPrimitive>) {
  return (
    <MenuItemPrimitive
      className={cnState(
        `${row} data-destructive:text-[color-mix(in_oklab,var(--destructive)_75%,var(--foreground))] dark:data-destructive:text-destructive data-destructive:data-highlighted:bg-destructive/10 data-destructive:data-highlighted:text-[color-mix(in_oklab,var(--destructive)_75%,var(--foreground))] dark:data-destructive:data-highlighted:bg-destructive/20 dark:data-destructive:data-highlighted:text-destructive [&[data-destructive]_svg]:text-current`,
        className,
      )}
      {...props}
    />
  )
}

function CheckIcon() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.25" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M20 6 9 17l-5-5" />
    </svg>
  )
}

function ChevronRightIcon() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m9 18 6-6-6-6" />
    </svg>
  )
}

const indicator = 'pointer-events-none absolute left-2 flex size-4 items-center justify-center [&_svg]:text-current'

/** A setting that toggles. The check comes with it. */
function MenuCheckboxItem({ className, children, ...props }: React.ComponentProps<typeof MenuCheckboxItemPrimitive>) {
  return (
    <MenuCheckboxItemPrimitive className={cnState(`${row} pl-8`, className)} {...props}>
      {(state) => (
        <>
          <MenuItemIndicator className={indicator}>
            <CheckIcon />
          </MenuItemIndicator>
          {typeof children === 'function' ? children(state) : children}
        </>
      )}
    </MenuCheckboxItemPrimitive>
  )
}

/** One choice in a `MenuRadioGroup`. The dot comes with it. */
function MenuRadioItem({ className, children, ...props }: React.ComponentProps<typeof MenuRadioItemPrimitive>) {
  return (
    <MenuRadioItemPrimitive className={cnState(`${row} pl-8`, className)} {...props}>
      {(state) => (
        <>
          <MenuItemIndicator className={indicator}>
            <span className="size-1.5 rounded-full bg-current" />
          </MenuItemIndicator>
          {typeof children === 'function' ? children(state) : children}
        </>
      )}
    </MenuRadioItemPrimitive>
  )
}

/** Opens its submenu on hover, ArrowRight or Enter. The chevron comes with it, and flips in right-to-left text. */
function MenuSubTrigger({ className, children, ...props }: React.ComponentProps<typeof MenuSubTriggerPrimitive>) {
  return (
    <MenuSubTriggerPrimitive className={cnState(`${row} data-open:bg-accent data-open:text-accent-foreground`, className)} {...props}>
      {(state) => (
        <>
          {typeof children === 'function' ? children(state) : children}
          <MenuItemIcon mirror className="ml-auto data-mirror:rtl:-scale-x-100">
            <ChevronRightIcon />
          </MenuItemIcon>
        </>
      )}
    </MenuSubTriggerPrimitive>
  )
}

function MenuGroupLabel({ className, ...props }: React.ComponentProps<typeof MenuGroupLabelPrimitive>) {
  return <MenuGroupLabelPrimitive className={cnState('px-2 py-1.5 text-xs font-medium text-muted-foreground', className)} {...props} />
}

function MenuSeparator({ className, ...props }: React.ComponentProps<typeof MenuSeparatorPrimitive>) {
  return <MenuSeparatorPrimitive className={cnState('-mx-1 my-1 h-px bg-border', className)} {...props} />
}

/** A key hint you place yourself. An item's `shortcut` prop renders one for you, formatted for the platform. */
function MenuShortcut({ className, ...props }: React.ComponentProps<typeof MenuShortcutPrimitive>) {
  return <MenuShortcutPrimitive className={cnState('ml-auto pl-4 text-xs tracking-widest text-muted-foreground', className)} {...props} />
}

export {
  Menu,
  MenuCheckboxItem,
  MenuContent,
  MenuContextTrigger,
  MenuGroup,
  MenuGroupLabel,
  MenuItem,
  MenuItemIcon,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuShortcut,
  MenuSub,
  MenuSubContent,
  MenuSubTrigger,
  MenuTrigger,
}
