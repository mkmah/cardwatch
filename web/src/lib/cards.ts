import { useQuery } from '@tanstack/react-query'
import { useMemo } from 'react'
import { cardsQuery } from '@/api/queries'
import type { Card } from '@/api/types'

export const bankName: Record<Card['bank'], string> = { hdfc: 'HDFC', icici: 'ICICI', axis: 'Axis' }

/** "Aurora ••1111" */
export function cardLabel(card: Card | undefined, id?: string): string {
  if (!card) return id ?? 'Unknown card'
  return card.last4 ? `${card.product} ••${card.last4}` : card.product
}

export function cardBank(card: Card | undefined): string {
  return card ? bankName[card.bank] : ''
}

export interface CardBook {
  list: Card[]
  get: (id: string) => Card | undefined
  label: (id: string) => string
  color: (id: string) => string
}

const fallback = 'var(--muted-foreground)'

export function cardBook(cards: Card[]): CardBook {
  const byId = new Map(cards.map((c) => [c.id, c]))
  return {
    list: cards,
    get: (id) => byId.get(id),
    label: (id) => cardLabel(byId.get(id), id),
    color: (id) => byId.get(id)?.color ?? fallback,
  }
}

/** The card registry, for names and stable colors. Empty until it loads. */
export function useCards(): CardBook {
  const { data } = useQuery(cardsQuery)
  return useMemo(() => cardBook(data ?? []), [data])
}
