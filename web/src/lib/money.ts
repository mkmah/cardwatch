import type { Paise } from '@/api/types'

const exact = new Intl.NumberFormat('en-IN', { style: 'currency', currency: 'INR', minimumFractionDigits: 2, maximumFractionDigits: 2 })
const whole = new Intl.NumberFormat('en-IN', { style: 'currency', currency: 'INR', maximumFractionDigits: 0 })
const grouped = new Intl.NumberFormat('en-IN', { maximumFractionDigits: 0 })

/** ₹1,23,456.78. Paise are exact integers, so the division never rounds a real amount. */
export function formatINR(paise: Paise): string {
  return exact.format(paise / 100)
}

/** ₹1,23,457, for chart ticks and dense tables. */
export function formatINRWhole(paise: Paise): string {
  return whole.format(Math.round(paise / 100))
}

/** ₹1.23L, ₹45.2K, ₹2.10Cr: axis ticks where width is scarce. */
export function formatINRShort(paise: Paise): string {
  const rupees = paise / 100
  const abs = Math.abs(rupees)
  const sign = rupees < 0 ? '-' : ''
  const scaled = (n: number, unit: string) => `${sign}₹${trim(n)}${unit}`
  if (abs >= 1e7) return scaled(abs / 1e7, 'Cr')
  if (abs >= 1e5) return scaled(abs / 1e5, 'L')
  if (abs >= 1e3) return scaled(abs / 1e3, 'K')
  return `${sign}₹${Math.round(abs)}`
}

function trim(n: number): string {
  return (n >= 100 ? n.toFixed(0) : n >= 10 ? n.toFixed(1) : n.toFixed(2)).replace(/\.?0+$/, '')
}

/** Splits ₹1,23,456.78 into "₹1,23,456" and ".80", so the paise can sit quieter. */
export function splitINR(paise: Paise): { rupees: string; paise: string } {
  const text = formatINR(paise)
  const dot = text.lastIndexOf('.')
  return { rupees: text.slice(0, dot), paise: text.slice(dot) }
}

export function formatCount(n: number): string {
  return grouped.format(n)
}

/** Percent change from `before` to `after`, or null when there was nothing before. */
export function percentChange(after: Paise, before: Paise): number | null {
  if (before === 0) return null
  return ((after - before) / before) * 100
}
