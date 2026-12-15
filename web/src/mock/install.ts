import { todayISO } from '@/lib/dates'
import { createMockFetch, type MockMode } from './server'

const KEY = 'cardwatch-mock-mode'

/**
 * Answers `/api` in the browser from fake fixtures. `sessionStorage['cardwatch-mock-mode']` switches
 * between `ok`, `empty`, `error` and `slow`, to see each page state.
 */
export function installMock(): void {
  const mode = (): MockMode => {
    try {
      return (sessionStorage.getItem(KEY) as MockMode | null) ?? 'ok'
    } catch {
      return 'ok'
    }
  }
  globalThis.fetch = createMockFetch(todayISO(), mode, globalThis.fetch.bind(globalThis))
  console.info(`cardwatch: mock API on. sessionStorage['${KEY}'] = ok | empty | error | slow`)
}
