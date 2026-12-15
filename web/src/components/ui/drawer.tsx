import type * as React from 'react'
import {
  Drawer,
  DrawerBackdrop,
  DrawerClose,
  DrawerContent as DrawerContentPrimitive,
  DrawerDescription as DrawerDescriptionPrimitive,
  DrawerHandle as DrawerHandlePrimitive,
  DrawerTitle as DrawerTitlePrimitive,
  DrawerTrigger,
} from '@ui-sdk/react/drawer'
import { renderElement, type RenderProp } from '@ui-sdk/react/primitive'
import { followMotionScale } from '@/lib/motion'
import { cn, cnState } from '@/lib/utils'

/** Calls the caller's ref after ours. */
function withRef<T>(ref: React.Ref<T> | undefined, ours: (node: T | null) => void) {
  return (node: T | null) => {
    ours(node)
    if (typeof ref === 'function') return ref(node)
    if (ref) ref.current = node
  }
}

/** The dim behind the sheet. The drawer drives its opacity as the sheet moves, so it only sets a color. `DrawerContent` renders one. */
function DrawerOverlay({ className, ref, ...props }: React.ComponentProps<typeof DrawerBackdrop>) {
  return <DrawerBackdrop ref={withRef(ref, followMotionScale)} className={cnState('fixed inset-0 z-50 bg-black/25 dark:bg-black/55', className)} {...props} />
}

/**
 * The sheet. The drawer places it at its `side` and moves it with `translate`, so this sets only its size, surface and corners.
 * A bottom sheet shows a grip, and its `after:` strip covers the gap when it is pulled past its height.
 */
function DrawerContent({ className, children, ref, ...props }: React.ComponentProps<typeof DrawerContentPrimitive>) {
  return (
    <>
      <DrawerOverlay />
      <DrawerContentPrimitive
        ref={withRef(ref, (node) => {
          followMotionScale(node)
          followMotionScale(node?.parentElement)
        })}
        className={cnState(
          'z-50 flex flex-col border-border bg-popover text-sm text-popover-foreground shadow-lg outline-hidden ' +
            'data-[side=bottom]:max-h-[85dvh] data-[side=bottom]:rounded-t-2xl data-[side=bottom]:border-t data-[side=bottom]:after:absolute data-[side=bottom]:after:inset-x-0 data-[side=bottom]:after:top-full data-[side=bottom]:after:h-screen data-[side=bottom]:after:bg-popover ' +
            'data-[side=top]:max-h-[85dvh] data-[side=top]:rounded-b-2xl data-[side=top]:border-b ' +
            'data-[side=left]:h-full data-[side=left]:w-3/4 data-[side=left]:max-w-sm data-[side=left]:border-r ' +
            'data-[side=right]:h-full data-[side=right]:w-3/4 data-[side=right]:max-w-sm data-[side=right]:border-l',
          className,
        )}
        {...props}
      >
        {(state) => (
          <>
            {state.side === 'bottom' && <div aria-hidden="true" data-slot="drawer-grip" className="mx-auto mt-3 h-1.5 w-12 shrink-0 rounded-full bg-muted-foreground/25" />}
            {typeof children === 'function' ? children(state) : children}
          </>
        )}
      </DrawerContentPrimitive>
    </>
  )
}

/** A grip that is also a button: a press moves to the next snap point, and arrow keys, Home and End choose one. Use it with `snapPoints`. */
function DrawerHandle({ className, ...props }: React.ComponentProps<typeof DrawerHandlePrimitive>) {
  return (
    <DrawerHandlePrimitive
      className={cnState(
        'mx-auto mt-3 h-1.5 w-12 shrink-0 cursor-grab rounded-full bg-muted-foreground/25 outline-none transition-[background-color,box-shadow] hover:bg-muted-foreground/40 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-popover',
        className,
      )}
      {...props}
    />
  )
}

function DrawerHeader({ className, render, ...props }: React.ComponentProps<'div'> & { render?: RenderProp }) {
  return renderElement('div', { ...props, 'data-slot': 'drawer-header', className: cn('flex flex-col gap-1.5 p-4', className) }, render)
}

function DrawerFooter({ className, render, ...props }: React.ComponentProps<'div'> & { render?: RenderProp }) {
  return renderElement('div', { ...props, 'data-slot': 'drawer-footer', className: cn('mt-auto flex flex-col gap-2 p-4', className) }, render)
}

function DrawerTitle({ className, ...props }: React.ComponentProps<typeof DrawerTitlePrimitive>) {
  return <DrawerTitlePrimitive className={cnState('text-base leading-none font-semibold tracking-tight', className)} {...props} />
}

function DrawerDescription({ className, ...props }: React.ComponentProps<typeof DrawerDescriptionPrimitive>) {
  return <DrawerDescriptionPrimitive className={cnState('text-sm text-muted-foreground', className)} {...props} />
}

export { Drawer, DrawerClose, DrawerContent, DrawerDescription, DrawerFooter, DrawerHandle, DrawerHeader, DrawerOverlay, DrawerTitle, DrawerTrigger }
