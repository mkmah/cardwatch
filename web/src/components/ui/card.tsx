import type * as React from 'react'
import { renderElement, type RenderProp } from '@ui-sdk/react/primitive'
import { cn } from '@/lib/utils'

type PartProps = React.ComponentProps<'div'> & { render?: RenderProp }

function part(slot: string, base: string, { className, render, ...props }: PartProps, attrs?: Record<string, string>) {
  return renderElement('div', { ...props, ...attrs, 'data-slot': slot, className: cn(base, className) }, render)
}

function Card({ size = 'default', ...props }: PartProps & { size?: 'default' | 'sm' }) {
  return part(
    'card',
    'group/card flex flex-col gap-6 rounded-2xl border border-border bg-card py-6 text-sm text-card-foreground shadow-sm data-[size=sm]:gap-4 data-[size=sm]:rounded-xl data-[size=sm]:py-4',
    props,
    { 'data-size': size },
  )
}

function CardHeader(props: PartProps) {
  return part(
    'card-header',
    'grid auto-rows-min items-start gap-1.5 px-6 group-data-[size=sm]/card:px-4 has-data-[slot=card-action]:grid-cols-[1fr_auto] [.border-b]:pb-6 group-data-[size=sm]/card:[.border-b]:pb-4',
    props,
  )
}

function CardTitle(props: PartProps) {
  return part('card-title', 'text-base leading-snug font-semibold tracking-tight', props)
}

function CardDescription(props: PartProps) {
  return part('card-description', 'text-sm text-muted-foreground', props)
}

function CardAction(props: PartProps) {
  return part('card-action', 'col-start-2 row-span-2 row-start-1 self-start justify-self-end', props)
}

function CardContent(props: PartProps) {
  return part('card-content', 'px-6 group-data-[size=sm]/card:px-4', props)
}

function CardFooter(props: PartProps) {
  return part('card-footer', 'flex items-center px-6 group-data-[size=sm]/card:px-4 [.border-t]:pt-6 group-data-[size=sm]/card:[.border-t]:pt-4', props)
}

export { Card, CardAction, CardContent, CardDescription, CardFooter, CardHeader, CardTitle }
