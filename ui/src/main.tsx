// One bundle, two windows (data/routes.ts): the tray flyout, or the settings
// page when the URL says `?view=settings`. The route is on `<html>` before
// React renders (index.css scopes scrollbars and the background to it).

import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'
import { SettingsPage } from './components/settings/SettingsPage'
import { TooltipProvider } from './components/ui/tooltip'
// The Fluent icons' base rules (headless entry, see components/fluent/icons.ts).
import '@fluentui/react-icons/headless/styles.css'
import { routeOf } from './data/routes'
import { initTheme } from './data/theme'
import './index.css'

const route = routeOf(location.search)
document.documentElement.dataset.view = route
initTheme()

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <TooltipProvider>{route === 'settings' ? <SettingsPage /> : <App />}</TooltipProvider>
  </StrictMode>,
)
