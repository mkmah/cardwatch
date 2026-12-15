import { useSyncExternalStore } from 'react'

export type ThemeChoice = 'light' | 'dark' | 'system'
const KEY = 'cardwatch-theme'
const listeners = new Set<() => void>()
const media = () => matchMedia('(prefers-color-scheme: dark)')

function read(): ThemeChoice {
  try {
    const v = localStorage.getItem(KEY)
    return v === 'light' || v === 'dark' ? v : 'system'
  } catch {
    return 'system'
  }
}

function apply(choice: ThemeChoice) {
  const dark = choice === 'dark' || (choice === 'system' && media().matches)
  document.documentElement.classList.toggle('dark', dark)
}

export function setTheme(choice: ThemeChoice) {
  try {
    if (choice === 'system') localStorage.removeItem(KEY)
    else localStorage.setItem(KEY, choice)
  } catch {
    // Storage can be blocked; the choice still applies for this visit.
  }
  apply(choice)
  listeners.forEach((l) => l())
}

// Follow the system setting whether or not anything that shows the theme is
// mounted; on phones the sidebar holding the theme menu is usually closed.
if (typeof window !== 'undefined') {
  media().addEventListener('change', () => {
    if (read() === 'system') apply('system')
  })
}

export function useTheme(): ThemeChoice {
  return useSyncExternalStore(
    (changed) => {
      listeners.add(changed)
      return () => listeners.delete(changed)
    },
    read,
    () => 'system',
  )
}
