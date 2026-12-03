// One Vite app, two windows: the tray flyout and the settings window load the
// same `index.html`; the settings window's URL carries `?view=settings`
// (tauri.conf.json), so the query is the route.

export type Route = 'flyout' | 'settings'

/** Which window the page is in: `?view=settings` (also `?view=Settings`), else the flyout. */
export function routeOf(search: string): Route {
  const view = new URLSearchParams(search).get('view')
  return view?.toLowerCase() === 'settings' ? 'settings' : 'flyout'
}
