import './styles.css'
import { createRoot } from 'react-dom/client'

import { App } from './app.tsx'
import { loadInitialState } from './router.tsx'

export const start = async () => {
  const initial = await loadInitialState()
  if (initial) {
    createRoot(document.getElementById('app')!).render(<App initial={initial} />)
  }
}
