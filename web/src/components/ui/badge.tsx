import type * as React from 'react'
import { renderElement, type RenderProp } from '@ui-sdk/react/primitive'
import { cva, type VariantProps } from 'class-variance-authority'
import { cn } from '@/lib/utils'

const badgeVariants = cva(
  'inline-flex h-5 w-fit shrink-0 items-center justify-center gap-1 overflow-hidden rounded-full border border-transparent px-2 text-xs font-medium whitespace-nowrap transition-[color,background-color,border-color,box-shadow] focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring aria-invalid:border-destructive [&>svg]:pointer-events-none [&>svg]:size-3',
  {
    variants: {
      variant: {
        default: 'bg-primary text-primary-foreground [a&]:hover:bg-primary/88',
        secondary: 'bg-secondary text-secondary-foreground [a&]:hover:bg-secondary/75',
        outline: 'border-border bg-card text-foreground [a&]:hover:bg-accent [a&]:hover:text-accent-foreground',
        ghost: 'text-muted-foreground [a&]:hover:bg-accent [a&]:hover:text-accent-foreground',
        destructive: 'bg-destructive/10 text-[color-mix(in_oklab,var(--destructive)_75%,var(--foreground))] dark:text-destructive [a&]:hover:bg-destructive/20 dark:bg-destructive/20',
        // For something happening now: a running step, a streaming reply.
        live: 'border-glow/30 bg-glow/8 text-[color-mix(in_oklab,var(--glow)_30%,var(--foreground))] dark:text-glow',
      },
    },
    defaultVariants: { variant: 'default' },
  },
)

type BadgeProps = React.ComponentProps<'span'> & VariantProps<typeof badgeVariants> & { render?: RenderProp }

function Badge({ className, variant, render, ...props }: BadgeProps) {
  return renderElement(
    'span',
    { ...props, 'data-slot': 'badge', 'data-variant': variant ?? 'default', className: cn(badgeVariants({ variant }), className) },
    render,
  )
}

export { Badge, badgeVariants, type BadgeProps }
