'use client'

import type * as React from 'react'
import { Button as ButtonPrimitive } from '@ui-sdk/react/button'
import { cva, type VariantProps } from 'class-variance-authority'
import { type Transition } from '@/lib/motion'
import { useTransition } from '@/lib/use-motion'
import { cnState } from '@/lib/utils'

const buttonVariants = cva(
  "relative inline-flex shrink-0 items-center justify-center gap-2 rounded-md text-sm font-medium whitespace-nowrap outline-none select-none transition-[color,background-color,border-color,box-shadow] not-data-disabled:data-pressing:scale-[0.97] focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring aria-invalid:border-destructive aria-invalid:ring-destructive/20 data-disabled:cursor-not-allowed data-disabled:opacity-50 data-disabled:shadow-none data-pending:cursor-progress data-pending:ring-2 data-pending:ring-glow/45 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  {
    variants: {
      variant: {
        default:
          'bg-primary bg-linear-to-b from-(--highlight) to-transparent text-primary-foreground shadow-sm not-data-disabled:hover:bg-primary/88',
        secondary: 'bg-secondary text-secondary-foreground shadow-[inset_0_1px_0_0_var(--highlight)] not-data-disabled:hover:bg-secondary/75',
        outline:
          'border border-border bg-card shadow-xs not-data-disabled:hover:bg-accent not-data-disabled:hover:text-accent-foreground dark:border-input dark:bg-input/25 dark:not-data-disabled:hover:bg-input/45',
        ghost: 'not-data-disabled:hover:bg-accent not-data-disabled:hover:text-accent-foreground dark:not-data-disabled:hover:bg-accent/70',
        destructive:
          'bg-destructive/10 text-[color-mix(in_oklab,var(--destructive)_75%,var(--foreground))] dark:text-destructive not-data-disabled:hover:bg-destructive/18 focus-visible:border-destructive/40 focus-visible:ring-destructive/25 dark:bg-destructive/20 dark:not-data-disabled:hover:bg-destructive/30',
        link: 'text-primary underline decoration-border decoration-1 underline-offset-4 not-data-disabled:hover:decoration-current',
      },
      size: {
        default: 'h-9 px-4 py-2 has-[>svg]:px-3',
        xs: "h-6 gap-1 rounded-sm px-2 text-xs has-[>svg]:px-1.5 [&_svg:not([class*='size-'])]:size-3",
        sm: 'h-8 gap-1.5 px-3 text-[13px] has-[>svg]:px-2.5',
        lg: 'h-10 rounded-lg px-6 has-[>svg]:px-4',
        icon: 'size-9',
        'icon-xs': "size-6 rounded-sm [&_svg:not([class*='size-'])]:size-3",
        'icon-sm': 'size-8',
        'icon-lg': 'size-10 rounded-lg',
      },
    },
    defaultVariants: { variant: 'default', size: 'default' },
  },
)

type ButtonProps = React.ComponentProps<typeof ButtonPrimitive> & VariantProps<typeof buttonVariants>

/** A press gives a little, and disabling fades it. */
const buttonMotion = { properties: ['scale', 'opacity'], duration: 'fast' } as const satisfies Transition

function Button({ className, variant, size, ref, ...props }: ButtonProps) {
  const motion = useTransition(buttonMotion, ref, { press: true })
  return (
    <ButtonPrimitive
      ref={motion}
      data-variant={variant ?? 'default'}
      data-size={size ?? 'default'}
      className={cnState(buttonVariants({ variant, size }), className)}
      {...props}
    />
  )
}

export { Button, buttonVariants, type ButtonProps }
