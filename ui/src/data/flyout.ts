// The flyout's page side (src-tauri `flyout.rs` / `app.rs`): the shell cannot
// see into the webview, so the page tells it what it needs to apply its
// rules — how tall the content laid out, whether a text field has focus (none
// in the flyout today; the rule stays for when one returns) — and hands Esc
// over. Where the pointer is, the shell's watchdog reads for itself: the
// window's hidden frame is outside the page, and a mouseleave the page sends
// is one the shell can do without.
// Inside the shell only (`mode === 'app'`); a browser tab has no flyout.

import { useEffect, type RefObject } from 'react'

import type { AppActions } from './source'

export interface FlyoutBridge {
  mode: string
  actions: AppActions
  /** The flyout surface (`main`): its hairline border is part of the height
   * the window needs, on top of the content's. */
  surface: RefObject<HTMLElement | null>
  /** The main content. */
  content: RefObject<HTMLElement | null>
}

/** The surface's own vertical chrome: its top and bottom borders, in CSS px
 * (the hairline is 1 px each). The content is laid out inside them, so the
 * window must be this much taller than the content. */
function chrome(surface: HTMLElement | null): number {
  if (!surface) return 0
  const style = getComputedStyle(surface)
  return (parseFloat(style.borderTopWidth) || 0) + (parseFloat(style.borderBottomWidth) || 0)
}

/** The window height the page needs, in CSS px: the content plus the
 * surface's chrome — rounded up, since a fraction of a pixel cut off is a
 * scrollbar. Null before the first layout. */
function contentHeight(bridge: FlyoutBridge): number | null {
  const main = bridge.content.current?.getBoundingClientRect().height ?? 0
  if (main <= 0) return null
  return Math.ceil(main) + chrome(bridge.surface.current)
}

/** A text field has focus: the shell keeps an unfocused flyout up for it. */
function editing(): boolean {
  const el = document.activeElement
  return el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && !el.disabled)
}

export function useFlyoutBridge(bridge: FlyoutBridge): void {
  const { mode, actions } = bridge

  // Editing state → `panel_editing`, and document blur → `panel_blur`. On
  // window blur any focused field is released too, so a stale "editing" never
  // holds a later hover-open up; notifying the shell also lets it close a
  // focused flyout at once when tao missed Focused(false) under WebView2.
  useEffect(() => {
    if (mode !== 'app') return
    let lastEditing = false
    const report = () => {
      const next = editing()
      if (next === lastEditing) return
      lastEditing = next
      void actions.panelEditing(next).catch(() => {})
    }
    // `focusout` fires before the next element is focused: read after.
    const focus = () => setTimeout(report, 0)
    const blur = () => {
      if (editing()) (document.activeElement as HTMLElement).blur()
      report()
      void actions.panelBlur().catch(() => {})
    }
    document.addEventListener('focusin', focus)
    document.addEventListener('focusout', focus)
    window.addEventListener('blur', blur)
    return () => {
      document.removeEventListener('focusin', focus)
      document.removeEventListener('focusout', focus)
      window.removeEventListener('blur', blur)
    }
  }, [mode, actions])

  // Content height → `set_panel_height`, only when the height actually changes.
  useEffect(() => {
    if (mode !== 'app') return
    let lastHeight: number | null = null
    const send = () => {
      const height = contentHeight(bridge)
      if (height === null || height === lastHeight) return
      lastHeight = height
      void actions.setPanelHeight(height).catch(() => {})
    }
    const observer = new ResizeObserver(send)
    if (bridge.content.current) observer.observe(bridge.content.current)
    send()
    return () => observer.disconnect()
    // `bridge` is re-read at call time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, actions, bridge.content, bridge.surface])

  // Esc closes the flyout.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || mode !== 'app') return
      void actions.closePanel().catch(() => {})
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [mode, actions])
}
