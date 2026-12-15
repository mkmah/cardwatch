import type * as React from 'react'
import {
  createToaster,
  toast,
  Toast as ToastPrimitive,
  ToastAction as ToastActionPrimitive,
  ToastClose as ToastClosePrimitive,
  ToastDescription as ToastDescriptionPrimitive,
  ToastRegion,
  type ToastRegionProps,
  ToastTitle as ToastTitlePrimitive,
  type ToastType,
} from '@ui-sdk/react/toast'
import { type Loop, type Transition } from '@/lib/motion'
import { useLoop, useTransition } from '@/lib/use-motion'
import { cnState } from '@/lib/utils'

// The stack. ui-sdk measures each toast and writes --toast-index, --toast-offset, --toast-height and the region's
// --toast-front-height and --toast-stack-height; these classes turn them into a pile that fans out on hover or focus.
// --dir is -1 for a stack on the bottom edge (it grows up) and 1 on the top edge (it grows down).
const region =
  'group/toaster fixed inset-auto z-[100] m-0 w-[min(22rem,calc(100vw-2rem))] overflow-visible border-0 bg-transparent p-0 text-popover-foreground [--gap:0.5rem] h-(--toast-front-height) data-expanded:h-[calc(var(--toast-stack-height)+(var(--toast-count)-1)*var(--gap))] data-[side=bottom]:bottom-[max(1rem,calc(var(--keyboard-inset,0px)+1rem))] data-[side=top]:top-4 data-[align=end]:end-4 data-[align=start]:start-4 data-[align=center]:left-1/2 data-[align=center]:-translate-x-1/2 [&>ol]:relative [&>ol]:m-0 [&>ol]:size-full [&>ol]:list-none [&>ol]:p-0'

const card =
  'absolute inset-x-0 flex items-start gap-3 overflow-hidden rounded-xl border border-border bg-popover p-4 pr-10 text-sm text-popover-foreground shadow-md outline-none select-none [--dir:-1] group-data-[side=bottom]/toaster:bottom-0 group-data-[side=top]/toaster:top-0 group-data-[side=top]/toaster:[--dir:1] h-(--toast-height) [z-index:calc(100-var(--toast-index))] [--y:calc(var(--toast-index)*var(--gap)*var(--dir))] [scale:calc(1-var(--toast-index)*0.05)] [translate:var(--toast-swipe-x,0px)_calc(var(--y)+var(--toast-swipe-y,0px))] transition-[box-shadow] not-data-front:not-data-expanded:h-(--toast-front-height) data-expanded:[--y:calc((var(--toast-offset)+var(--toast-index)*var(--gap))*var(--dir))] data-expanded:[scale:1] data-starting-style:data-front:[--y:calc(var(--dir)*-100%-1rem)] data-starting-style:not-data-front:opacity-0 data-ending-style:opacity-0 focus-visible:ring-2 focus-visible:ring-ring'

/** The stack fans out and settles: the region's height, and each toast's place, size and fade. */
const settle = { properties: ['height'], duration: 'slow' } as const satisfies Transition
const shift = { properties: ['translate', 'scale', 'opacity', 'height'], duration: 'slow' } as const satisfies Transition
const spin: Loop = { name: 'spin', keyframes: { rotate: ['0deg', '360deg'] }, duration: 0.9, ease: 'linear' }

function Icon({ children, className, ref }: { children: React.ReactNode; className?: string; ref?: React.Ref<SVGSVGElement> }) {
  return (
    <svg ref={ref} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" className={className}>
      {children}
    </svg>
  )
}

/** One glyph per type. The loading spinner is a live state, so it turns in --glow, and holds still at --motion-scale: 0. */
const icons: Partial<Record<ToastType, React.ReactNode>> = {
  success: (
    <Icon className="text-success">
      <circle cx="12" cy="12" r="10" />
      <path d="m9 12 2 2 4-4" />
    </Icon>
  ),
  error: (
    <Icon className="text-destructive">
      <circle cx="12" cy="12" r="10" />
      <path d="m15 9-6 6" />
      <path d="m9 9 6 6" />
    </Icon>
  ),
  warning: (
    <Icon className="text-warning">
      <path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3" />
      <path d="M12 9v4" />
      <path d="M12 17h.01" />
    </Icon>
  ),
  info: (
    <Icon className="text-muted-foreground">
      <circle cx="12" cy="12" r="10" />
      <path d="M12 16v-4" />
      <path d="M12 8h.01" />
    </Icon>
  ),
  loading: <Spinner />,
}

function Spinner() {
  return (
    <Icon ref={useLoop(spin)} className="text-glow lumen-spin">
      <path d="M21 12a9 9 0 1 1-6.22-8.56" />
    </Icon>
  )
}

/** One toast. A swipe follows the finger; letting go settles it back or away. */
function Toast({ className, ref, ...props }: React.ComponentProps<typeof ToastPrimitive>) {
  const motion = useTransition(shift, ref, { still: '[data-swiping]' })
  return <ToastPrimitive ref={motion} className={cnState(card, className)} {...props} />
}

function ToastTitle({ className, ...props }: React.ComponentProps<typeof ToastTitlePrimitive>) {
  return <ToastTitlePrimitive className={cnState('leading-5 font-medium', className)} {...props} />
}

function ToastDescription({ className, ...props }: React.ComponentProps<typeof ToastDescriptionPrimitive>) {
  return <ToastDescriptionPrimitive className={cnState('leading-5 text-muted-foreground', className)} {...props} />
}

function ToastAction({ className, ...props }: React.ComponentProps<typeof ToastActionPrimitive>) {
  return (
    <ToastActionPrimitive
      className={cnState(
        'inline-flex h-7 shrink-0 items-center self-center rounded-md bg-primary px-2.5 text-xs font-medium text-primary-foreground shadow-sm outline-none transition-[background-color,box-shadow] hover:bg-primary/88 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-popover data-pending:cursor-progress data-pending:ring-2 data-pending:ring-glow/45',
        className,
      )}
      {...props}
    />
  )
}

function CloseIcon() {
  return (
    <Icon>
      <path d="M18 6 6 18" />
      <path d="m6 6 12 12" />
    </Icon>
  )
}

/** Dismisses the toast. Without children it is an × in the corner. */
function ToastClose({ className, children, ...props }: React.ComponentProps<typeof ToastClosePrimitive>) {
  return (
    <ToastClosePrimitive
      aria-label={children ? undefined : 'Close'}
      className={cnState(
        children
          ? 'inline-flex h-7 shrink-0 items-center self-center rounded-md border border-border bg-card px-2.5 text-xs font-medium shadow-xs outline-none transition-[background-color,box-shadow] hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring'
          : 'absolute top-2.5 right-2.5 inline-flex size-6 items-center justify-center rounded-md text-muted-foreground outline-none transition-[color,background-color,box-shadow] hover:bg-accent hover:text-accent-foreground focus-visible:ring-2 focus-visible:ring-ring [&_svg]:size-3.5',
        className,
      )}
      {...props}
    >
      {children ?? <CloseIcon />}
    </ToastClosePrimitive>
  )
}

/**
 * Place once near the app's root, then call `toast()` from anywhere. It stacks the newest in front, fans out on hover or focus,
 * pauses timers while you read, and dismisses on a swipe toward its edge or Escape. F6 moves focus into it and back.
 */
function Toaster({ className, side = 'bottom', align = 'end', children, ref, ...props }: ToastRegionProps) {
  const motion = useTransition(settle, ref)
  return (
    <ToastRegion ref={motion} side={side} align={align} className={cnState(region, className)} {...props}>
      {children ??
        ((data) => (
          <Toast>
            {data.type && icons[data.type] && <span className="mt-0.5 flex shrink-0 [&_svg]:size-4">{icons[data.type]}</span>}
            <div className="flex min-w-0 flex-1 flex-col gap-0.5">
              <ToastTitle />
              <ToastDescription />
            </div>
            <ToastAction />
            {data.cancel && <ToastClose action={data.cancel.onCancel}>{data.cancel.label}</ToastClose>}
            {data.dismissible !== false && <ToastClose />}
          </Toast>
        ))}
    </ToastRegion>
  )
}

export { createToaster, toast, Toast, ToastAction, ToastClose, ToastDescription, Toaster, ToastTitle }
