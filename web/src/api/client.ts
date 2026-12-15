import type {
  ApiErrorBody,
  Card,
  CategorySpend,
  Charges,
  Forecast,
  Health,
  MerchantSpend,
  MonthlyReward,
  MonthlySpend,
  Overview,
  PendingList,
  Recurring,
  StatementDetail,
  StatementSummary,
  SyncResult,
  TxnFilters,
  TxnPage,
} from './types'

export class ApiError extends Error {
  readonly status: number
  readonly code: string
  constructor(status: number, code: string, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.code = code
  }
}

type Params = Record<string, string | number | undefined>
type Fetch = (input: string, init?: RequestInit) => Promise<Response>

function query(params: Params = {}): string {
  const search = new URLSearchParams()
  for (const [key, value] of Object.entries(params)) if (value !== undefined && value !== '') search.set(key, String(value))
  const s = search.toString()
  return s ? `?${s}` : ''
}

async function parseError(response: Response): Promise<ApiError> {
  const body = (await response.json().catch(() => null)) as ApiErrorBody | null
  return new ApiError(response.status, body?.error?.code ?? 'http_error', body?.error?.message ?? `${response.status} ${response.statusText}`.trim())
}

/** One function per route. `fetchImpl` is looked up on each call, so the dev mock can replace `fetch`. */
export function createApi(fetchImpl: Fetch = (input, init) => globalThis.fetch(input, init)) {
  async function request<T>(method: 'GET' | 'POST' | 'PUT', path: string, body?: unknown): Promise<T> {
    const headers: Record<string, string> = { accept: 'application/json' }
    if (method !== 'GET') headers['x-cardwatch'] = '1'
    if (body !== undefined) headers['content-type'] = 'application/json'
    let response: Response
    try {
      response = await fetchImpl(path, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) })
    } catch {
      throw new ApiError(0, 'unreachable', 'cardwatch is not running on this Mac.')
    }
    if (!response.ok) throw await parseError(response)
    try {
      return (await response.json()) as T
    } catch {
      // Usually a static server or another app answering on cardwatch's port.
      throw new ApiError(response.status, 'not_cardwatch', 'Something other than cardwatch answered.')
    }
  }
  const get = <T>(path: string, params?: Params) => request<T>('GET', `/api${path}${query(params)}`)

  return {
    overview: () => get<Overview>('/overview'),
    cards: () => get<Card[]>('/cards'),
    statements: (params: { card?: string; from?: string; to?: string } = {}) => get<StatementSummary[]>('/statements', params),
    statement: (id: string) => get<StatementDetail>(`/statements/${encodeURIComponent(id)}`),
    spendMonthly: (from: string, to: string) => get<MonthlySpend[]>('/spend/monthly', { from, to }),
    spendCategories: (month: string, card?: string) => get<CategorySpend[]>('/spend/categories', { month, card }),
    topMerchants: (params: { from?: string; to?: string; limit?: number; card?: string }) => get<MerchantSpend[]>('/merchants/top', params),
    recurring: () => get<Recurring>('/recurring'),
    forecast: () => get<Forecast>('/forecast'),
    charges: (from?: string, to?: string) => get<Charges>('/charges', { from, to }),
    rewardsMonthly: () => get<MonthlyReward[]>('/rewards/monthly'),
    txns: (filters: TxnFilters) => get<TxnPage>('/txns', { ...filters }),
    pending: (card?: string) => get<PendingList>('/pending', { card }),
    health: () => get<Health>('/health'),
    markPaid: (id: string, paidOn?: string) =>
      request<StatementSummary>('POST', `/api/statements/${encodeURIComponent(id)}/paid`, paidOn ? { paid_on: paidOn } : {}),
    setCategory: (merchant: string, category: string) =>
      request<{ updated: number }>('PUT', `/api/merchants/${encodeURIComponent(merchant)}/category`, { category }),
    sync: () => request<SyncResult>('POST', '/api/sync'),
  }
}

export type Api = ReturnType<typeof createApi>

export const api = createApi()
