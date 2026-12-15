import * as React from 'react'
import { bindLoop, bindTransition, type Loop, type Transition, type TransitionOptions } from '@/lib/motion'

/** Binds with `bind` while the element is mounted, and passes the element on to the caller's `ref`. */
function useBound<T extends HTMLElement | SVGElement>(bind: (el: T) => () => void, ref: React.Ref<T> | undefined, deps: unknown[]): React.RefCallback<T> {
  // eslint-disable-next-line react-hooks/exhaustive-deps
  return React.useCallback((el: T | null) => {
    if (!el) return
    const unbind = bind(el)
    const unref = assignRef(ref, el)
    return () => {
      unbind()
      unref()
    }
  }, [ref, ...deps])
}

function assignRef<T>(ref: React.Ref<T> | undefined, el: T): () => void {
  if (typeof ref === 'function') {
    const cleanup = ref(el)
    return typeof cleanup === 'function' ? cleanup : () => ref(null)
  }
  if (ref) {
    ref.current = el
    return () => {
      ref.current = null
    }
  }
  return () => {}
}

/** A ref that moves its element with `transition`. Pass the caller's `ref` through it. */
export function useTransition<T extends HTMLElement | SVGElement>(transition: Transition, ref?: React.Ref<T>, options: TransitionOptions = {}): React.RefCallback<T> {
  const { watch, still, press } = options
  return useBound<T>((el) => bindTransition(el, transition, { watch, still, press }), ref, [transition, watch, still, press])
}

/** A ref that runs `loop` on its element while its CSS names it. Pass the caller's `ref` through it. */
export function useLoop<T extends HTMLElement | SVGElement>(loop: Loop, ref?: React.Ref<T>, options: Pick<TransitionOptions, 'watch'> = {}): React.RefCallback<T> {
  const { watch } = options
  return useBound<T>((el) => bindLoop(el, loop, { watch }), ref, [loop, watch])
}
