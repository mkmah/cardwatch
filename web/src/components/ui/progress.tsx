'use client'

import type * as React from 'react'
import {
  Progress as ProgressPrimitive,
  ProgressIndicator as ProgressIndicatorPrimitive,
  ProgressLabel as ProgressLabelPrimitive,
  ProgressTrack as ProgressTrackPrimitive,
  ProgressValue as ProgressValuePrimitive,
} from '@ui-sdk/react/progress'
import { transitions, type Loop } from '@/lib/motion'
import { useLoop, useTransition } from '@/lib/use-motion'
import { cnState } from '@/lib/utils'

/** The root. With no children it renders a bare track. Compose ProgressLabel, ProgressValue and ProgressTrack for more. */
function Progress({ className, children, ...props }: React.ComponentProps<typeof ProgressPrimitive>) {
  return (
    <ProgressPrimitive className={cnState('flex w-full flex-wrap items-center justify-between gap-x-3 gap-y-2', className)} {...props}>
      {children ?? (
        <ProgressTrack>
          <ProgressIndicator />
        </ProgressTrack>
      )}
    </ProgressPrimitive>
  )
}

function ProgressTrack({ className, ...props }: React.ComponentProps<typeof ProgressTrackPrimitive>) {
  return <ProgressTrackPrimitive className={cnState('relative h-1.5 w-full overflow-hidden rounded-full bg-muted shadow-[inset_0_1px_1px_0_color-mix(in_oklab,var(--foreground)_8%,transparent)]', className)} {...props} />
}

/** The indeterminate bar's pass across the track. */
const slide: Loop = { name: 'progress-slide', keyframes: { translate: ['-100% 0', '300% 0'] }, duration: 1.4 }

/** Its width tracks the value. While indeterminate it slides across the track instead. */
function ProgressIndicator({ className, ref, ...props }: React.ComponentProps<typeof ProgressIndicatorPrimitive>) {
  const motion = useTransition(transitions.fill, useLoop(slide, ref))
  return (
    <ProgressIndicatorPrimitive
      ref={motion}
      className={cnState(
        'h-full rounded-full bg-primary data-indeterminate:w-2/5 data-indeterminate:bg-transparent data-indeterminate:bg-linear-to-r data-indeterminate:from-transparent data-indeterminate:via-glow data-indeterminate:to-transparent data-indeterminate:lumen-progress-slide',
        className,
      )}
      {...props}
    />
  )
}

function ProgressLabel({ className, ...props }: React.ComponentProps<typeof ProgressLabelPrimitive>) {
  return <ProgressLabelPrimitive className={cnState('text-sm font-medium', className)} {...props} />
}

function ProgressValue({ className, ...props }: React.ComponentProps<typeof ProgressValuePrimitive>) {
  return <ProgressValuePrimitive className={cnState('text-sm text-muted-foreground tabular-nums', className)} {...props} />
}

export { Progress, ProgressIndicator, ProgressLabel, ProgressTrack, ProgressValue }
