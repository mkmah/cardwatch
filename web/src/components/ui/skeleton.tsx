'use client'

import type * as React from 'react'
import { renderElement, type RenderProp } from '@ui-sdk/react/primitive'
import { type Loop } from '@/lib/motion'
import { useLoop } from '@/lib/use-motion'
import { cn } from '@/lib/utils'

/** A loading placeholder. Hidden from assistive technology: mark the region that loads with `aria-busy` instead. */
/** A band of light passing over the placeholder. */
const pulse: Loop = { name: 'pulse', keyframes: { backgroundPosition: ['150% 0', '-50% 0'] }, duration: 1.8 }

function Skeleton({ className, render, ref, ...props }: React.ComponentProps<'div'> & { render?: RenderProp }) {
  const motion = useLoop(pulse, ref)
  return renderElement(
    'div',
    { 'aria-hidden': true, ...props, ref: motion, 'data-slot': 'skeleton', className: cn('lumen-pulse rounded-md bg-muted', className) },
    render,
  )
}

export { Skeleton }
