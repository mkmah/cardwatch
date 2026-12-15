import { cn } from 'cn'

export { cn }

/**
 * Puts a component's own classes under a ui-sdk part's `className`, which may be a function of
 * the part's state. The caller's classes come last, so they win.
 */
export function cnState<State>(base: string, className: string | ((state: State) => string | undefined) | undefined) {
  return typeof className === 'function' ? (state: State) => cn(base, className(state)) : cn(base, className)
}

/** `--motion-scale` where `el` sits: 0 under reduced motion or when an app turns motion off. For motion JavaScript drives. */
export function motionScale(el: Element): number {
  const scale = parseFloat(getComputedStyle(el).getPropertyValue('--motion-scale'))
  return Number.isFinite(scale) ? scale : 1
}

export type MotionDuration = 'fast' | 'base' | 'slow'
export type MotionEase = 'out' | 'spring' | 'linear'
/** A cubic Bézier's four numbers, or a function from progress to eased progress. Both are what `motion` takes as `ease`. */
export type Easing = readonly [number, number, number, number] | ((t: number) => number)

/**
 * Seconds and easing for an animation that starts on `el` now, from the tokens where it sits:
 * `--motion-duration-<duration>` (or `duration` seconds) times `--motion-scale`, and
 * `--motion-ease-<ease>`. Read at the start of every animation, so a theme or a runtime change
 * applies to the next one. Under reduced motion the scale is 0, and so is the duration.
 */
export function motionTiming(el: Element, duration: MotionDuration | number, ease: MotionEase = 'out'): { duration: number; ease: Easing } {
  const style = getComputedStyle(el)
  const seconds = typeof duration === 'number' ? duration : parseTime(style.getPropertyValue(`--motion-duration-${duration}`))
  return {
    duration: seconds * motionScale(el),
    ease: ease === 'linear' ? linear : parseEasing(style.getPropertyValue(`--motion-ease-${ease}`)),
  }
}

const linear = (t: number) => t

function parseTime(value: string): number {
  const number = parseFloat(value)
  if (!Number.isFinite(number)) return 0
  return value.trim().endsWith('ms') ? number / 1000 : number
}

const easings = new Map<string, Easing>()

/** `cubic-bezier(…)` as its four numbers and `linear(…)` as a function. Anything else is linear. */
function parseEasing(value: string): Easing {
  const css = value.trim()
  const known = easings.get(css)
  if (known) return known
  const args = /^(cubic-bezier|linear)\((.*)\)$/s.exec(css)
  let easing: Easing = linear
  if (args?.[1] === 'cubic-bezier') {
    const [x1 = 0, y1 = 0, x2 = 1, y2 = 1] = args[2]!.split(',').map(Number)
    easing = [x1, y1, x2, y2]
  } else if (args?.[1] === 'linear') easing = piecewise(args[2]!)
  easings.set(css, easing)
  return easing
}

/** CSS `linear()` stops, like `0, 0.5 40%, 1`. A stop without a position sits halfway between its neighbors' positions. */
function piecewise(stops: string): (t: number) => number {
  const points = stops.split(',').map((stop) => {
    const [value = '0', at] = stop.trim().split(/\s+/)
    return { y: Number(value), x: at === undefined ? undefined : parseFloat(at) / 100 }
  })
  if (points.length < 2) return linear
  points[0]!.x ??= 0
  points.at(-1)!.x ??= 1
  for (let i = 1; i < points.length - 1; i++) {
    if (points[i]!.x !== undefined) continue
    let next = i + 1
    while (points[next]!.x === undefined) next++
    const from = points[i - 1]!.x!
    const step = (points[next]!.x! - from) / (next - i + 1)
    for (let j = i; j < next; j++) points[j]!.x = from + step * (j - i + 1)
  }
  return (t) => {
    if (t <= 0) return points[0]!.y
    for (let i = 1; i < points.length; i++) {
      const a = points[i - 1]!
      const b = points[i]!
      if (t <= b.x!) return b.x! === a.x! ? b.y : a.y + ((b.y - a.y) * (t - a.x!)) / (b.x! - a.x!)
    }
    return points.at(-1)!.y
  }
}

/**
 * Writes `text` to the clipboard and says whether it landed. The write fails without a clipboard
 * API (an insecure origin) or when the browser refuses it, and never throws.
 */
export async function copyText(text: string): Promise<boolean> {
  if (typeof navigator === 'undefined' || !navigator.clipboard?.writeText) return false
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    return false
  }
}
