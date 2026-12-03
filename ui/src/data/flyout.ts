// The flyout's page side (src-tauri `flyout.rs` / `app.rs`): the shell cannot
// see into the webview, so the page tells it what it needs to apply its
// rules — whether the pointer is over the panel's content, whether a text
// field has focus, how tall the content laid out — and hands Esc over.
// Inside the shell only (`mode === 'app'`); a browser tab has no flyout.

import { useEffect, type RefObject } from 'react'
import type { AppActions, View } from './source'

export interface FlyoutBridge {
  mode: string
  actions: AppActions
  view: View
  setView(view: View): void
  /** The main content (always laid out). */
  content: RefObject<HTMLElement | null>
  /** The settings slide-over (laid out even while hidden): its header plus
   * its content column is the height it needs. */
  settings: RefObject<HTMLElement | null>
}

/** The settings slide-over's height: its header plus its padded content. */
function settingsHeight(dialog: HTMLElement | null): number {
  if (!dialog) return 0
  const header = dialog.querySelector('header')?.getBoundingClientRect().height ?? 0
  const body = dialog.querySelector('[data-settings-content]')?.getBoundingClientRect().height ?? 0
  return header + body
}

/** The page's content height: the main view, or the taller of it and the
 * open slide-over (which covers it). */
function contentHeight(bridge: FlyoutBridge): number | null {
  const main = bridge.content.current?.getBoundingClientRect().height ?? 0
  if (bridge.view !== 'settings') return main > 0 ? Math.ceil(main) : null
  return Math.ceil(Math.max(main, settingsHeight(bridge.settings.current)))
}

/** A text field has focus: the shell keeps an unclicked flyout up for it. */
function editing(): boolean {
  const el = document.activeElement
  return el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && !el.disabled)
}

export function useFlyoutBridge(bridge: FlyoutBridge): void {
  const { mode, actions, view, setView } = bridge

  // Pointer and editing state → `panel_hover`. On window blur the field
  // is released too, so a stale "editing" never holds a later hover-open up.
  useEffect(() => {
    if (mode !== 'app') return
    let inside = false
    const report = () => void actions.panelHover(inside, editing()).catch(() => {})
    const enter = () => {
      inside = true
      report()
    }
    const leave = () => {
      inside = false
      report()
    }
    // `focusout` fires before the next element is focused: read after.
    const focus = () => setTimeout(report, 0)
    const blur = () => {
      if (editing()) (document.activeElement as HTMLElement).blur()
      report()
    }
    const root = document.documentElement
    root.addEventListener('mouseenter', enter)
    root.addEventListener('mouseleave', leave)
    document.addEventListener('focusin', focus)
    document.addEventListener('focusout', focus)
    window.addEventListener('blur', blur)
    return () => {
      root.removeEventListener('mouseenter', enter)
      root.removeEventListener('mouseleave', leave)
      document.removeEventListener('focusin', focus)
      document.removeEventListener('focusout', focus)
      window.removeEventListener('blur', blur)
    }
  }, [mode, actions])

  // Content height → `set_panel_height`, whenever the layout changes.
  useEffect(() => {
    if (mode !== 'app') return
    const send = () => {
      const height = contentHeight(bridge)
      if (height !== null) void actions.setPanelHeight(height).catch(() => {})
    }
    const observer = new ResizeObserver(send)
    if (bridge.content.current) observer.observe(bridge.content.current)
    const settingsBody = bridge.settings.current?.querySelector('[data-settings-content]')
    if (settingsBody) observer.observe(settingsBody)
    send()
    return () => observer.disconnect()
    // `view` changes which element counts; `bridge` is re-read at call time.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, actions, view, bridge.content, bridge.settings])

  // Esc: back from the slide-over, else close the flyout.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || mode !== 'app') return
      if (view === 'settings') setView('main')
      else void actions.closePanel().catch(() => {})
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [mode, actions, view, setView])
}
