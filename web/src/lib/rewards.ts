import { formatCount } from './money'

/** "1,184 points", "₹1,184 cashback", "20 NeuCoins". */
export function rewardText(amount: number, unit: string): string {
  if (unit === 'inr_cashback') return `₹${formatCount(amount)} cashback`
  if (unit === 'neucoins') return `${formatCount(amount)} NeuCoins`
  return `${formatCount(amount)} ${amount === 1 ? 'point' : 'points'}`
}
