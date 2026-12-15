import { useCards } from '@/lib/cards'
import { cn } from '@/lib/utils'

export function CardSwatch({ color, className }: { color: string; className?: string }) {
  return <span aria-hidden="true" className={cn('inline-block size-2.5 shrink-0 rounded-[3px]', className)} style={{ background: color }} />
}

/** A card's color and name: the one way a card is shown everywhere. */
export function CardTag({ id, short = false, className }: { id: string; short?: boolean; className?: string }) {
  const cards = useCards()
  const card = cards.get(id)
  return (
    <span className={cn('inline-flex min-w-0 items-center gap-2', className)}>
      <CardSwatch color={cards.color(id)} />
      <span className="truncate">{short && card ? card.product : cards.label(id)}</span>
      {short && card?.last4 && <span className="text-muted-foreground">••{card.last4}</span>}
    </span>
  )
}

/** Several cards on one statement: ICICI's two cards read as one line. */
export function CardsTag({ ids, className }: { ids: string[]; className?: string }) {
  const cards = useCards()
  const first = cards.get(ids[0] ?? '')
  return (
    <span className={cn('inline-flex min-w-0 items-center gap-2', className)}>
      <span className="flex -space-x-0.5">
        {ids.map((id) => (
          <CardSwatch key={id} color={cards.color(id)} className="ring-2 ring-card" />
        ))}
      </span>
      <span className="truncate">
        {first?.product ?? ids[0]}{' '}
        <span className="text-muted-foreground">{ids.map((id) => (cards.get(id)?.last4 ? `••${cards.get(id)?.last4}` : '')).join(' ')}</span>
      </span>
    </span>
  )
}
