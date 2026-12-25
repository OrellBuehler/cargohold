const { basePath, layout, trailingSlash } = JSON.parse(
  document.getElementById('cargohold')!.textContent!,
)

Object.assign(globalThis, {
  cargoholdEnv: { NEXT_BASE_PATH: basePath, NEXT_TRAILING_SLASH: String(Boolean(trailingSlash)) },
})

const root = document.documentElement

if (/\biPhone\b/.test(navigator.userAgent)) {
  document
    .querySelector('meta[name=viewport]')!
    .setAttribute('content', 'width=device-width, initial-scale=1, maximum-scale=1')
}

if (layout) {
  root.lang = layout.languageCode
  root.dir = layout.dir
  root.dataset.theme = layout.theme
  root.toggleAttribute('data-enhanced-contrast', Boolean(layout.highContrastMode))
}
if (!layout || layout.themeSource === 'fallback') {
  root.dataset.theme = matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
}
