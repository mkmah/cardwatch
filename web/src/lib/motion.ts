import { animate } from 'motion/mini'
import { motionScale, motionTiming, type Easing, type MotionDuration, type MotionEase } from '@/lib/utils'

type Property = Extract<keyof CSSStyleDeclaration, string>
/** An element with inline style: HTML, or SVG like a chevron icon. */
type Styled = HTMLElement | SVGElement
type Values = Partial<Record<Property, string>>
type Controls = ReturnType<typeof animate>

/** How an element moves between the states its CSS describes. */
export interface Transition {
  /** The properties that move, camelCased as in `element.style`: `opacity`, `scale`, `height`. */
  properties: readonly Property[]
  duration: MotionDuration
  ease?: MotionEase
}

export interface TransitionOptions {
  /** An ancestor, found with `closest`, whose attributes also change the element's state, as `group-data-open:` does. */
  watch?: string
  /** While the element matches this selector it jumps to each state instead of moving, like a toast being swiped. */
  still?: string
  /**
   * Marks the element `data-pressing` while a pointer or Space holds it down, for CSS to style the
   * press (`data-pressing:scale-[0.97]`). `:active` changes no attribute, so it can't start motion.
   */
  press?: boolean
}

/** The shared transitions. An item with its own passes a `Transition` of its own. */
export const transitions = {
  /** Menus, selects, comboboxes, popovers, tooltips and cards: a quick fade, shrink and blur. */
  popup: { properties: ['opacity', 'scale', 'filter'], duration: 'fast' },
  /** A dialog: the popup's motion at the base duration. */
  dialog: { properties: ['opacity', 'scale', 'filter'], duration: 'base' },
  fade: { properties: ['opacity'], duration: 'base' },
  /** A panel that opens to ui-sdk's measured height. */
  panel: { properties: ['height', 'opacity'], duration: 'base' },
  /** A chevron or caret that turns with its trigger. */
  turn: { properties: ['rotate'], duration: 'base' },
  /** A check or a radio dot appearing. */
  indicator: { properties: ['scale', 'opacity'], duration: 'fast' },
  /** A pressed control giving a little. */
  press: { properties: ['scale'], duration: 'fast' },
  /** A bar or ring filling to its value. */
  fill: { properties: ['width'], duration: 'slow' },
} as const satisfies Record<string, Transition>

/**
 * A looping animation. It runs while the element's computed `--lumen-loop` names it, which the
 * loop's utility class sets, so CSS variants such as `group-data-[status=running]:lumen-shimmer`
 * still decide when it runs.
 */
export interface Loop {
  name: string
  /** Keyframes in motion's shape: each property's values through one iteration. */
  keyframes: Record<string, readonly string[]>
  /** Seconds per iteration at `--motion-scale: 1`. */
  duration: number
  /** Applied to each step between keyframes, as CSS animations apply theirs. */
  ease?: MotionEase
  /** Where each keyframe sits in the iteration, from 0 to 1. */
  times?: readonly number[]
}

/** The shared loops. Their utilities live in foundation. */
export const loops = {
  /** A band of light crossing a live label. */
  shimmer: { name: 'shimmer', keyframes: { backgroundPosition: ['100% 0', '-100% 0'] }, duration: 2.2, ease: 'linear' },
  /** A live indicator's halo breathing. */
  breathe: {
    name: 'breathe',
    keyframes: {
      boxShadow: [
        '0 0 0 0 color-mix(in oklab, var(--glow) 40%, transparent)',
        '0 0 0 5px color-mix(in oklab, var(--glow) 0%, transparent)',
        '0 0 0 0 color-mix(in oklab, var(--glow) 40%, transparent)',
      ],
    },
    duration: 1.8,
  },
  /** The streaming caret blinking. It moves `--lumen-caret`, which the caret reads as its opacity. */
  caret: { name: 'caret', keyframes: { '--lumen-caret': ['1', '1', '0.2', '0.2'] }, times: [0, 0.5, 0.5, 1], duration: 1, ease: 'linear' },
} as const satisfies Record<string, Loop>

// --- Page changes -----------------------------------------------------------------------------

const listeners = new Set<() => void>()
let stopWatching: (() => void) | undefined

/**
 * Calls `listener` when the page may have changed under every element: the reduced-motion
 * preference, or a style or class change on `<html>` or `<body>`, where apps set
 * `--motion-scale` and the theme. A scale set anywhere else reaches the next animation as it starts.
 */
function onPageChange(listener: () => void): () => void {
  listeners.add(listener)
  if (!stopWatching) {
    const changed = () => listeners.forEach((call) => call())
    const observer = new MutationObserver(changed)
    observer.observe(document.documentElement, { attributes: true })
    observer.observe(document.body, { attributes: true })
    const media = matchMedia('(prefers-reduced-motion: reduce)')
    media.addEventListener('change', changed)
    stopWatching = () => {
      observer.disconnect()
      media.removeEventListener('change', changed)
      stopWatching = undefined
    }
  }
  return () => {
    listeners.delete(listener)
    if (listeners.size === 0) stopWatching?.()
  }
}

// --- Binding ----------------------------------------------------------------------------------

const canAnimate = (el: Element) => typeof el.animate === 'function'
const ownAnimations = (el: Element) => Element.prototype.getAnimations.call(el)

function read(el: Styled, properties: readonly Property[]): Values {
  const style = getComputedStyle(el)
  return Object.fromEntries(properties.map((p) => [p, style[p]]))
}

const sizes = new Set<Property>(['height', 'width'])

/**
 * Whether `property` is `auto` as CSS specifies it, though `getComputedStyle` reports pixels. CSS
 * never animates to or from `auto`, so neither does this: a panel that ui-sdk sets to its auto
 * height once open then follows its content as it grows. Browsers without `computedStyleMap` move it.
 */
function isAuto(el: Styled, property: Property): boolean {
  return sizes.has(property) && 'computedStyleMap' in el && String(el.computedStyleMap().get(property)) === 'auto'
}

function attributeChanges(el: Element, watched: Element | undefined, update: () => void): () => void {
  const observer = new MutationObserver(update)
  observer.observe(el, { attributes: true })
  if (watched) observer.observe(watched, { attributes: true })
  return () => observer.disconnect()
}

/**
 * ui-sdk asks an element for its animations at the moment its enter or exit starts, and waits for
 * them. Answering that call is the one moment that is early enough, so the element brings its
 * motion up to date first, and the answer includes it.
 */
function answerAnimations(el: Element, update: () => void): () => void {
  const own = Object.hasOwn(el, 'getAnimations') ? el.getAnimations : undefined
  const ask = own ?? el.getAnimations
  el.getAnimations = (options) => {
    update()
    return ask.call(el, options)
  }
  return () => {
    if (own) el.getAnimations = own
    else delete (el as { getAnimations?: unknown }).getAnimations
  }
}

interface Moving {
  controls: Controls
  /** The Web Animations it runs, to read what the element's CSS says underneath them. */
  effects: Animation[]
  to: Values
  /** The element's inline values before it moved. motion writes its end values inline; these go back. */
  inline: Values
  exiting: boolean
}

/**
 * Moves `el` between the states its CSS describes, whenever its attributes (or `watch`'s) change.
 * In `data-starting-style` it jumps: that is where an enter starts. An exit, once started, plays
 * out, since ui-sdk unmounts the element when it ends.
 */
export function bindTransition(el: Styled, { properties, duration, ease }: Transition, { watch, still, press }: TransitionOptions = {}) {
  // Without Web Animations (a server, jsdom) every state lands at once, as CSS has it.
  if (!canAnimate(el)) return () => {}
  const watched = (watch && el.parentElement?.closest(watch)) || undefined
  /**
   * What the element shows at rest, to move from when its state changes. Read once the commit
   * that mounts it is done, so a page of bound elements costs one style recalculation, not one each.
   */
  let last: Values | undefined
  queueMicrotask(() => (last ??= read(el, properties)))
  let moving: Moving | undefined

  /** What the element's CSS says now, under any animation of ours. */
  const target = () => {
    if (!moving) return read(el, properties)
    for (const effect of moving.effects) if (effect.effect instanceof KeyframeEffect) effect.effect.target = null
    const values = read(el, properties)
    for (const effect of moving.effects) if (effect.effect instanceof KeyframeEffect) effect.effect.target = el
    return values
  }

  const settle = () => {
    if (!moving) return
    for (const p of properties) el.style[p as 'opacity'] = moving.inline[p] ?? ''
    moving = undefined
  }

  const stop = () => {
    moving?.controls.cancel()
    settle()
  }

  function update() {
    if (el.hasAttribute('data-starting-style') || (still && el.matches(still))) {
      stop()
      last = read(el, properties)
      return
    }
    if (moving?.exiting && el.hasAttribute('data-ending-style')) return
    const to = target()
    if (moving && properties.every((p) => to[p] === moving!.to[p])) return
    const from = moving ? read(el, properties) : (last ?? to)
    stop()
    last = to
    const changed = properties.filter((p) => from[p] !== to[p] && !isAuto(el, p))
    const timing = motionTiming(el, duration, ease)
    if (changed.length === 0 || timing.duration <= 0) return
    const before = new Set(ownAnimations(el))
    const controls = animate(el, Object.fromEntries(changed.map((p) => [p, [from[p] ?? '', to[p] ?? '']])), timing)
    const self: Moving = {
      controls,
      effects: ownAnimations(el).filter((a) => !before.has(a)),
      to,
      inline: Object.fromEntries(properties.map((p) => [p, el.style[p as 'opacity']])),
      exiting: el.hasAttribute('data-ending-style'),
    }
    moving = self
    controls.finished.then(() => moving === self && settle(), () => {})
  }

  /**
   * Some values change at rest without a change to the element's attributes: a panel's auto height
   * as its content grows, colors when the page's theme changes. Keep `last` true to the screen, or
   * the next state change would start from a stale value.
   */
  const rest = () => {
    if (!moving) last = read(el, properties)
  }
  const sized = properties.some((p) => /^(height|width|top|left)$/.test(p)) ? new ResizeObserver(rest) : undefined
  sized?.observe(el)
  // A scale of 0 set while it moves finishes it where it was going.
  const unpage = onPageChange(() => (moving && motionScale(el) === 0 ? moving.controls.complete() : rest()))

  const unobserve = attributeChanges(el, watched, update)
  const unanswer = answerAnimations(el, update)
  const unpress = press ? bindPress(el) : undefined
  return () => {
    unobserve()
    unanswer()
    unpress?.()
    unpage()
    sized?.disconnect()
  }
}

function bindPress(el: Styled): () => void {
  const down = (event: Event) => {
    if (event instanceof KeyboardEvent && (event.key !== ' ' || event.repeat)) return
    el.setAttribute('data-pressing', '')
  }
  const up = (event: Event) => {
    if (event instanceof KeyboardEvent && event.key !== ' ') return
    el.removeAttribute('data-pressing')
  }
  const downs = ['pointerdown', 'keydown'] as const
  const ups = ['pointerup', 'pointercancel', 'pointerleave', 'keyup', 'blur'] as const
  downs.forEach((type) => el.addEventListener(type, down))
  ups.forEach((type) => el.addEventListener(type, up))
  return () => {
    downs.forEach((type) => el.removeEventListener(type, down))
    ups.forEach((type) => el.removeEventListener(type, up))
    el.removeAttribute('data-pressing')
  }
}

/** Runs `loop` on `el` while its computed `--lumen-loop` names it and `--motion-scale` is above 0. */
export function bindLoop(el: Styled, loop: Loop, { watch }: Pick<TransitionOptions, 'watch'> = {}) {
  if (!canAnimate(el)) return () => {}
  const watched = (watch && el.parentElement?.closest(watch)) || undefined
  let running: { controls: Controls; scale: number } | undefined

  function update() {
    const scale = motionScale(el)
    const on = getComputedStyle(el).getPropertyValue('--lumen-loop').trim() === loop.name && scale > 0
    if (on && running?.scale === scale) return
    running?.controls.cancel()
    running = undefined
    if (!on) return
    const { duration, ease } = motionTiming(el, loop.duration, loop.ease)
    const steps = Object.values(loop.keyframes)[0]!.length - 1
    running = {
      scale,
      controls: animate(el, loop.keyframes as Record<string, string[]>, {
        duration,
        ease: steps > 1 ? (Array<Easing>(steps).fill(ease) as never) : (ease as never),
        repeat: Infinity,
        ...(loop.times && { times: [...loop.times] }),
      }),
    }
  }

  let bound = true
  queueMicrotask(() => bound && update())
  const unobserve = attributeChanges(el, watched, update)
  const unscale = onPageChange(update)
  return () => {
    bound = false
    unobserve()
    unscale()
    running?.controls.cancel()
  }
}

/**
 * Scales Web Animations that ui-sdk itself starts on `el`, like the drawer's sheet following a drag,
 * by `--motion-scale` as each one starts. ui-sdk times them from the gesture's velocity, so Lumen
 * keeps its physics and only applies the scale.
 */
export function followMotionScale(el: Element | null | undefined) {
  if (!el || following.has(el) || !canAnimate(el)) return
  following.add(el)
  const start = el.animate
  el.animate = function (keyframes, options) {
    return start.call(this, keyframes, scaleTiming(options, motionScale(this)))
  }
}

const following = new WeakSet<Element>()

function scaleTiming(options: number | KeyframeAnimationOptions | undefined, scale: number) {
  if (scale === 1 || options === undefined) return options
  if (typeof options === 'number') return options * scale
  if (typeof options.duration !== 'number') return options
  return { ...options, duration: options.duration * scale, ...(options.delay !== undefined && { delay: options.delay * scale }) }
}
