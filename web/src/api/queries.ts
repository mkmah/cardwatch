import { keepPreviousData, queryOptions, useMutation, useQueryClient, type QueryClient } from '@tanstack/react-query'
import { todayISO } from '@/lib/dates'
import { withPaid } from '@/lib/dues'
import { api } from './client'
import type { Overview, StatementDetail, StatementSummary, TxnFilters, TxnPage } from './types'

export const overviewQuery = queryOptions({ queryKey: ['overview'], queryFn: api.overview })
export const cardsQuery = queryOptions({ queryKey: ['cards'], queryFn: api.cards, staleTime: 5 * 60_000 })
export const statementsQuery = (filters: { card?: string; from?: string; to?: string } = {}) =>
  queryOptions({ queryKey: ['statements', filters], queryFn: () => api.statements(filters) })
export const statementQuery = (id: string) => queryOptions({ queryKey: ['statement', id], queryFn: () => api.statement(id) })
export const spendMonthlyQuery = (from: string, to: string) =>
  queryOptions({ queryKey: ['spend', 'monthly', from, to], queryFn: () => api.spendMonthly(from, to) })
export const categoriesQuery = (month: string, card?: string) =>
  queryOptions({ queryKey: ['spend', 'categories', month, card ?? null], queryFn: () => api.spendCategories(month, card), placeholderData: keepPreviousData })
export const merchantsQuery = (params: { from?: string; to?: string; limit?: number; card?: string }) =>
  queryOptions({ queryKey: ['merchants', params], queryFn: () => api.topMerchants(params), placeholderData: keepPreviousData })
export const recurringQuery = queryOptions({ queryKey: ['recurring'], queryFn: api.recurring })
export const forecastQuery = queryOptions({ queryKey: ['forecast'], queryFn: api.forecast })
export const chargesQuery = (from?: string, to?: string) =>
  queryOptions({ queryKey: ['charges', from ?? null, to ?? null], queryFn: () => api.charges(from, to) })
export const rewardsQuery = queryOptions({ queryKey: ['rewards'], queryFn: api.rewardsMonthly })
export const txnsQuery = (filters: TxnFilters) =>
  queryOptions({ queryKey: ['txns', filters], queryFn: () => api.txns(filters), placeholderData: keepPreviousData })
export const pendingQuery = (card?: string) =>
  queryOptions({ queryKey: ['pending', card ?? null], queryFn: () => api.pending(card), placeholderData: keepPreviousData })

/** Marks a statement paid. The overview, lists and detail show it at once and roll back on failure. */
export function useMarkPaid() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: ({ id }: { id: string }) => api.markPaid(id),
    onMutate: async ({ id }) => {
      await client.cancelQueries({ queryKey: ['overview'] })
      await client.cancelQueries({ queryKey: ['statement', id] })
      const paidOn = todayISO()
      const snapshot = snapshotOf(client, [['overview'], ['statements'], ['statement', id]])
      client.setQueryData<Overview>(['overview'], (o) => o && withPaid(o, id, paidOn))
      const paid = <T extends StatementSummary>(s: T): T => (s.id === id ? { ...s, paid_on: paidOn, due_state: 'paid' } : s)
      client.setQueriesData<StatementSummary[]>({ queryKey: ['statements'] }, (list) => list?.map(paid))
      client.setQueryData<StatementDetail>(['statement', id], (s) => s && paid(s))
      return snapshot
    },
    onError: (_error, _vars, snapshot) => snapshot?.restore(),
    onSettled: (_data, _error, { id }) =>
      Promise.all([
        client.invalidateQueries({ queryKey: ['overview'] }),
        client.invalidateQueries({ queryKey: ['statements'] }),
        client.invalidateQueries({ queryKey: ['statement', id] }),
      ]),
  })
}

/** Recategorizes every row of a merchant. Visible rows change at once and roll back on failure. */
export function useSetCategory() {
  const client = useQueryClient()
  return useMutation({
    mutationFn: ({ merchant, category }: { merchant: string; category: string }) => api.setCategory(merchant, category),
    onMutate: async ({ merchant, category }) => {
      await client.cancelQueries({ queryKey: ['txns'] })
      await client.cancelQueries({ queryKey: ['statement'] })
      const snapshot = snapshotOf(client, [['txns'], ['statement']])
      const fix = <T extends { merchant: string; category: string }>(t: T): T => (t.merchant === merchant ? { ...t, category } : t)
      client.setQueriesData<TxnPage>({ queryKey: ['txns'] }, (page) => page && { ...page, rows: page.rows.map(fix) })
      client.setQueriesData<StatementDetail>({ queryKey: ['statement'] }, (s) => s && { ...s, txns: s.txns.map(fix) })
      return snapshot
    },
    onError: (_error, _vars, snapshot) => snapshot?.restore(),
    onSettled: () => Promise.all(['txns', 'statement', 'spend', 'merchants'].map((key) => client.invalidateQueries({ queryKey: [key] }))),
  })
}

export function useSync() {
  const client = useQueryClient()
  return useMutation({ mutationFn: api.sync, onSuccess: () => client.invalidateQueries() })
}

/** Saves every cached query under the given keys, so a failed optimistic update can put them back. */
function snapshotOf(client: QueryClient, keys: unknown[][]) {
  const saved = keys.flatMap((queryKey) => client.getQueriesData({ queryKey }))
  return { restore: () => saved.forEach(([key, data]) => client.setQueryData(key, data)) }
}
