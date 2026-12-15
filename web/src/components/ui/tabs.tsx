'use client'

import type * as React from 'react'
import {
  Tabs as TabsPrimitive,
  TabsIndicator,
  TabsList as TabsListPrimitive,
  TabsPanel,
  TabsTab,
} from '@ui-sdk/react/tabs'
import { cva, type VariantProps } from 'class-variance-authority'
import { type Transition } from '@/lib/motion'
import { useTransition } from '@/lib/use-motion'
import { cnState } from '@/lib/utils'

function Tabs({ className, ...props }: React.ComponentProps<typeof TabsPrimitive>) {
  return <TabsPrimitive className={cnState('group/tabs flex gap-2 data-[orientation=horizontal]:flex-col', className)} {...props} />
}

const tabsListVariants = cva(
  'group/tabs-list relative inline-flex w-fit items-center justify-center text-muted-foreground group-data-[orientation=vertical]/tabs:h-fit group-data-[orientation=vertical]/tabs:flex-col group-data-[orientation=vertical]/tabs:items-stretch',
  {
    variants: {
      variant: {
        default: 'rounded-lg bg-muted p-[3px] group-data-[orientation=horizontal]/tabs:h-9',
        line: 'gap-1 bg-transparent group-data-[orientation=horizontal]/tabs:h-9',
      },
    },
    defaultVariants: { variant: 'default' },
  },
)

/**
 * Holds the tabs and a marker that slides to the selected one: a raised pill by default, an
 * underline with `variant="line"`. The marker is ui-sdk's TabsIndicator, measured from the list.
 */
function TabsList({
  className,
  variant,
  children,
  ...props
}: Omit<React.ComponentProps<typeof TabsListPrimitive>, 'children'> & { children?: React.ReactNode } & VariantProps<typeof tabsListVariants>) {
  return (
    <TabsListPrimitive data-variant={variant ?? 'default'} className={cnState(tabsListVariants({ variant }), className)} {...props}>
      {children}
      <TabsMarker />
    </TabsListPrimitive>
  )
}

/** Glides to the selected tab. Its first placement, with no direction yet, lands without moving. */
const glide = { properties: ['top', 'left', 'width', 'height', 'opacity'], duration: 'base' } as const satisfies Transition

function TabsMarker() {
  const motion = useTransition(glide, undefined, { still: '[data-activation-direction=none]' })
  return <TabsIndicator ref={motion} className="pointer-events-none absolute top-(--active-tab-top) left-(--active-tab-left) z-0 h-(--active-tab-height) w-(--active-tab-width) rounded-md bg-background shadow-sm not-data-visible:opacity-0 dark:border dark:border-input dark:bg-input/40 group-data-[variant=line]/tabs-list:rounded-full group-data-[variant=line]/tabs-list:border-0 group-data-[variant=line]/tabs-list:bg-foreground group-data-[variant=line]/tabs-list:shadow-none group-data-[variant=line]/tabs-list:group-data-[orientation=horizontal]/tabs:top-auto group-data-[variant=line]/tabs-list:group-data-[orientation=horizontal]/tabs:-bottom-px group-data-[variant=line]/tabs-list:group-data-[orientation=horizontal]/tabs:h-0.5 group-data-[variant=line]/tabs-list:group-data-[orientation=vertical]/tabs:left-auto group-data-[variant=line]/tabs-list:group-data-[orientation=vertical]/tabs:-right-px group-data-[variant=line]/tabs-list:group-data-[orientation=vertical]/tabs:w-0.5" />
}

function TabsTrigger({ className, ...props }: React.ComponentProps<typeof TabsTab>) {
  return (
    <TabsTab
      className={cnState(
        "relative z-10 inline-flex h-full flex-1 items-center justify-center gap-1.5 rounded-md px-2.5 py-1 text-sm font-medium whitespace-nowrap text-muted-foreground outline-none transition-[color,box-shadow] not-data-disabled:hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring data-selected:text-foreground data-disabled:cursor-not-allowed data-disabled:opacity-50 group-data-[orientation=vertical]/tabs:w-full group-data-[orientation=vertical]/tabs:justify-start group-data-[orientation=vertical]/tabs:py-1.5 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
        className,
      )}
      {...props}
    />
  )
}

/** Fades in from the side the selection moved toward. The panel it replaces leaves at once, so the layout never holds two. */
const enter = { properties: ['opacity', 'translate'], duration: 'base' } as const satisfies Transition

function TabsContent({ className, ref, ...props }: React.ComponentProps<typeof TabsPanel>) {
  const motion = useTransition(enter, ref)
  return (
    <TabsPanel
      ref={motion}
      className={cnState(
        'flex-1 rounded-md text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring data-starting-style:opacity-0 data-[activation-direction=right]:data-starting-style:translate-x-1.5 data-[activation-direction=left]:data-starting-style:-translate-x-1.5 data-[activation-direction=down]:data-starting-style:translate-y-1.5 data-[activation-direction=up]:data-starting-style:-translate-y-1.5 data-ending-style:hidden',
        className,
      )}
      {...props}
    />
  )
}

export { Tabs, TabsContent, TabsList, TabsTrigger, tabsListVariants }
