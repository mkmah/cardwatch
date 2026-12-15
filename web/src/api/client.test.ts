import { describe, expect, test, vi } from 'vite-plus/test'
import { ApiError, createApi } from './client'

function recorder(response: () => Response) {
  const calls: Array<{ url: string; init: RequestInit | undefined }> = []
  const fetch = vi.fn(async (url: string, init?: RequestInit) => {
    calls.push({ url, init })
    return response()
  })
  return { calls, api: createApi(fetch) }
}

const ok = (body: unknown) => () =>
  new Response(JSON.stringify(body), {
    status: 200,
    headers: { 'content-type': 'application/json' },
  })

describe('createApi', () => {
  test('GETs build the query string and drop empty params', async () => {
    const { calls, api } = recorder(ok({ rows: [], total: 0 }))
    await api.txns({ q: 'uber', card: 'axis-harbor', category: '', page: 2, page_size: 50 })
    expect(calls[0]!.url).toBe('/api/txns?q=uber&card=axis-harbor&page=2&page_size=50')
    expect(calls[0]!.init?.method).toBe('GET')
  })

  test('GETs carry no X-Cardwatch header', async () => {
    const { calls, api } = recorder(ok([]))
    await api.cards()
    expect(new Headers(calls[0]!.init?.headers).has('x-cardwatch')).toBe(false)
  })

  test('mutations send X-Cardwatch: 1 and a JSON body', async () => {
    const { calls, api } = recorder(ok({ updated: 14 }))
    await expect(api.setCategory('Uber Eats', 'Dining')).resolves.toEqual({ updated: 14 })
    const { url, init } = calls[0]!
    expect(url).toBe('/api/merchants/Uber%20Eats/category')
    expect(init?.method).toBe('PUT')
    const headers = new Headers(init?.headers)
    expect(headers.get('x-cardwatch')).toBe('1')
    expect(headers.get('content-type')).toBe('application/json')
    expect(init?.body).toBe(JSON.stringify({ category: 'Dining' }))
  })

  test('marking paid posts to the statement and sends the date when given', async () => {
    const { calls, api } = recorder(ok({}))
    await api.markPaid('abc123', '2026-12-10')
    await api.markPaid('abc123')
    expect(calls.map((c) => [c.url, c.init?.method, c.init?.body])).toEqual([
      ['/api/statements/abc123/paid', 'POST', '{"paid_on":"2026-12-10"}'],
      ['/api/statements/abc123/paid', 'POST', '{}'],
    ])
    expect(new Headers(calls[1]!.init?.headers).get('x-cardwatch')).toBe('1')
  })

  test('error bodies become an ApiError with the server code and message', async () => {
    const { api } = recorder(() => new Response(JSON.stringify({ error: { code: 'not_found', message: 'No statement with that id.' } }), { status: 404 }))
    const error = await api.statement('missing').catch((e: unknown) => e)
    expect(error).toBeInstanceOf(ApiError)
    expect(error).toMatchObject({
      status: 404,
      code: 'not_found',
      message: 'No statement with that id.',
    })
  })

  test('a non-JSON error still becomes an ApiError', async () => {
    const { api } = recorder(() => new Response('bad gateway', { status: 502, statusText: 'Bad Gateway' }))
    await expect(api.overview()).rejects.toMatchObject({
      status: 502,
      code: 'http_error',
      message: '502 Bad Gateway',
    })
  })

  test('a refused connection says the server is not running', async () => {
    const api = createApi(() => Promise.reject(new TypeError('Failed to fetch')))
    await expect(api.forecast()).rejects.toMatchObject({ status: 0, code: 'unreachable' })
  })

  test('a page instead of JSON is reported as the wrong server, not a parse error', async () => {
    const { api } = recorder(
      () =>
        new Response('<!doctype html><html></html>', {
          status: 200,
          headers: { 'content-type': 'text/html' },
        }),
    )
    const error = await api.overview().catch((e: unknown) => e)
    expect(error).toBeInstanceOf(ApiError)
    expect(error).toMatchObject({ status: 200, code: 'not_cardwatch' })
  })
})
