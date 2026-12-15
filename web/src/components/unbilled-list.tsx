import { useQuery } from '@tanstack/react-query'
import { pendingQuery } from '@/api/queries'
import type { PendingTxn } from '@/api/types'
import { CardSwatch, CardTag } from '@/components/card-tag'
import { Money } from '@/components/money'
import { Section } from '@/components/page'
import { bankName } from '@/lib/cards'
import { formatDay } from '@/lib/dates'
import { cn } from '@/lib/utils'

/**
 * Card transactions from bank alert emails that no statement covers yet. Kept apart from statement
 * rows and out of every total.
 */
export function UnbilledList({ card }: { card?: string }) {
  const { data, isPending } = useQuery(pendingQuery(card))
  if (isPending) return <p className="py-6 text-sm text-muted-foreground">Loading…</p>
  if (!data || data.rows.length === 0) return <p className="py-6 text-sm text-muted-foreground">Nothing unbilled. Every alert so far is on a statement.</p>
  const n = data.rows.length
  return (
    <Section
      className="sm:min-h-0 sm:flex-1"
      contentClassName="sm:min-h-0 sm:flex-1 sm:overflow-auto"
      title={
        <span>
          <Money value={data.total} />{' '}
          <span className="font-normal text-muted-foreground">
            across {n} {n === 1 ? 'alert' : 'alerts'}
          </span>
        </span>
      }
      description="From bank alert emails, so a missed email means a missing row. Not in any total. Each one moves to Billed when its statement arrives."
    >
      <ul aria-label="Unbilled transactions" className="flex flex-col divide-y divide-border">
        {data.rows.map((t) => (
          <PendingRow key={t.id} txn={t} />
        ))}
      </ul>
    </Section>
  )
}

function PendingRow({ txn }: { txn: PendingTxn }) {
  return (
    <li className="grid grid-cols-[minmax(0,1fr)_auto] items-baseline gap-x-4 gap-y-1 py-2.5 text-sm sm:grid-cols-[8.5rem_minmax(0,13rem)_minmax(0,1fr)_3rem_7rem]">
      <span className="col-span-2 row-start-2 flex min-w-0 flex-wrap items-baseline gap-x-2 text-xs text-muted-foreground sm:col-span-1 sm:row-start-1 sm:text-sm sm:text-foreground">
        {formatDay(txn.date)}
        {txn.time && <span className="text-muted-foreground tabular-nums">{txn.time.slice(0, 5)}</span>}
        <span className="flex min-w-0 items-baseline gap-2 sm:hidden">
          · <PendingCard txn={txn} /> · {CHANNEL[txn.channel]}
        </span>
      </span>
      <PendingCard txn={txn} className="hidden sm:inline-flex" />
      <span className="row-start-1 min-w-0 truncate sm:col-start-3" title={txn.merchant}>
        {txn.merchant}
      </span>
      <span className="hidden text-muted-foreground sm:block">{CHANNEL[txn.channel]}</span>
      <Money value={txn.amount} className="row-start-1 text-right text-muted-foreground sm:col-start-5" />
    </li>
  )
}

const CHANNEL: Record<PendingTxn['channel'], string> = { card: 'Card', upi: 'UPI' }

/** The card's tag, or the bank and number from the email when the registry has no such card. */
function PendingCard({ txn, className }: { txn: PendingTxn; className?: string }) {
  if (txn.card_id) return <CardTag id={txn.card_id} short className={className} />
  return (
    <span className={cn('inline-flex min-w-0 items-center gap-2', className)} title="No card in cards.toml has this number">
      <CardSwatch color="var(--muted-foreground)" />
      <span className="truncate">
        {bankName[txn.bank]} <span className="text-muted-foreground">••{txn.card_last4}</span>
      </span>
    </span>
  )
}
