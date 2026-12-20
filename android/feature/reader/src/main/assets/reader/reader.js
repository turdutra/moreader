// The page of the WebView reader for MOBI, AZW3 and FB2 (ADR 0013). It is the Android twin of
// web/src/lib/reader/epub.ts: foliate-js renders the book, this file wires it to the app.
//
// The app talks to it with `window.moreader.<command>(json)` (evaluateJavascript on the main
// frame) and hears back through `window.moreaderHost.postMessage(text)` (an androidx.webkit web
// message listener, restricted to this origin; the app ignores messages from other frames).
// The book is a same-origin file the app downloaded with its own HTTP client: this page never
// reaches the network, and neither can the book (CSP + the app's request policy).
import '../foliate/view.js'
import { isMarkupType, sanitizeMarkup } from './sanitize.js'

const host = document.getElementById('host')
const post = message => {
  try {
    window.moreaderHost.postMessage(JSON.stringify(message))
  } catch {
    // no host (opened in a plain browser): nothing to tell
  }
}

let view = null
let rtl = false
let fixed = false

function actionForTap(x, width) {
  if (width <= 0) return 'toggle-chrome'
  const f = x / width
  if (f < 0.25) return rtl ? 'next' : 'prev'
  if (f > 0.75) return rtl ? 'prev' : 'next'
  return 'toggle-chrome'
}

function actionForKey(key) {
  switch (key) {
    case 'ArrowRight':
    case 'PageDown':
    case ' ':
      return rtl && key === 'ArrowRight' ? 'prev' : 'next'
    case 'ArrowLeft':
    case 'PageUp':
      return rtl ? 'next' : 'prev'
    default:
      return null
  }
}

const toToc = items => (items ?? []).map(item => ({
  label: (item.label ?? '').trim() || '—',
  href: item.href,
  subitems: item.subitems?.length ? toToc(item.subitems) : undefined,
}))

const titleOf = book => {
  const t = book.metadata?.title
  if (typeof t === 'string') return t
  if (t && typeof t === 'object') return Object.values(t)[0] ?? ''
  return ''
}

function onSectionLoaded(doc) {
  doc.addEventListener('keydown', event => {
    const action = actionForKey(event.key)
    if (action) {
      event.preventDefault()
      post({ type: 'action', action })
    }
  })
  doc.addEventListener('click', event => {
    // Links are handled by foliate; a text selection must not turn the page.
    if (event.target?.closest?.('a[href]')) return
    if (doc.defaultView?.getSelection()?.toString()) return
    const frame = doc.defaultView?.frameElement
    if (!frame) return
    const x = frame.getBoundingClientRect().left + event.clientX - host.getBoundingClientRect().left
    post({ type: 'action', action: actionForTap(x, host.getBoundingClientRect().width) })
  })
}

function relocation(v, sectionFraction, loc) {
  const index = loc.section.current
  return {
    type: 'relocate',
    fraction: loc.fraction,
    // MOBI and FB2 sections are numbered (their `id` is a number): the locator wants text.
    href: String(v.book.sections[index]?.id ?? ''),
    sectionIndex: index,
    sectionCount: loc.section.total,
    progression: typeof sectionFraction === 'number' && Number.isFinite(sectionFraction)
      ? Math.min(1, Math.max(0, sectionFraction)) : null,
    cfi: loc.cfi ?? null,
    title: loc.tocItem?.label ?? null,
  }
}

function apply(settings) {
  if (!settings) return
  document.documentElement.style.background = settings.background
  document.body.style.background = settings.background
  const r = view?.renderer
  if (!r || fixed) return
  r.setAttribute('flow', settings.flow)
  r.setAttribute('gap', `${settings.gap}%`)
  r.setAttribute('max-inline-size', `${settings.maxInline}px`)
  if (settings.flow === 'paginated') r.setAttribute('animated', '')
  else r.removeAttribute('animated')
  r.setStyles?.(settings.css)
}

async function restore(target) {
  const v = view
  if (!v) return
  try {
    if (target?.kind === 'cfi') {
      await v.init({ lastLocation: target.cfi })
    } else if (target?.kind === 'href') {
      // A saved `href` is a section id; MOBI/FB2 sections are numbered and cannot resolve one.
      const byId = v.book.sections.findIndex(s => String(s.id) === target.href)
      const resolved = byId >= 0 ? { index: byId } : v.book.resolveHref(target.href)
      if (resolved) await v.renderer.goTo({ index: resolved.index, anchor: target.progression })
      else await v.init({})
    } else if (target?.kind === 'fraction') {
      await v.init({ lastLocation: { fraction: target.fraction } })
    } else {
      await v.init({})
    }
  } catch (e) {
    // A position that no longer fits the file (it was replaced): start from the beginning.
    console.warn('Cannot restore the saved position', e)
    await v.init({})
  }
}

async function open({ url, fileName, mimeType, restore: target, settings }) {
  try {
    let response
    try {
      response = await fetch(url)
    } catch {
      throw new Error('Cannot read the book file.')
    }
    if (!response.ok) throw new Error(`The book file is not available (${response.status}).`)
    const file = new File([await response.blob()], fileName, { type: mimeType })

    const v = document.createElement('foliate-view')
    v.style.display = 'block'
    v.style.width = '100%'
    v.style.height = '100%'
    host.append(v)
    view = v
    try {
      await v.open(file)
    } catch (e) {
      v.remove()
      view = null
      throw new Error(e instanceof Error && e.message ? `Cannot open this book: ${e.message}` : 'Cannot open this book.')
    }
    const { book } = v
    rtl = book.dir === 'rtl'
    fixed = v.isFixedLayout

    // Layer 1 of 2 (the CSP is the other): refuse script files, clean every chapter.
    book.transformTarget?.addEventListener('load', event => {
      if (event.detail.isScript) event.detail.allow = false
    })
    book.transformTarget?.addEventListener('data', event => {
      const detail = event.detail
      if (!isMarkupType(detail.type)) return
      const type = detail.type
      detail.data = Promise.resolve(detail.data).then(data => (typeof data === 'string' ? sanitizeMarkup(data, type) : data))
    })

    v.addEventListener('load', event => onSectionLoaded(event.detail.doc))
    v.addEventListener('external-link', event => {
      event.preventDefault()
      post({ type: 'external', url: String(event.detail.href_ ?? '') })
    })
    // foliate's own `relocate` has the position in the whole book but not inside the chapter; the
    // renderer's has the chapter fraction. The view's handler runs first, so `lastLocation` is current.
    v.renderer.addEventListener('relocate', event => {
      const loc = v.lastLocation
      if (loc) post(relocation(v, event.detail.fraction, loc))
    })

    apply(settings)
    post({ type: 'opened', title: titleOf(book), toc: toToc(book.toc), rtl, fixedLayout: fixed })
    await restore(target)
  } catch (e) {
    post({ type: 'error', message: e instanceof Error ? e.message : 'Cannot open this book.' })
  }
}

window.moreader = {
  open,
  apply,
  restore,
  next: () => view?.next(),
  prev: () => view?.prev(),
  goToHref: href => view?.goTo(href),
  goToFraction: fraction => view?.goToFraction(fraction),
}
window.addEventListener('error', event => post({ type: 'error', message: String(event.message ?? 'error') }))
post({ type: 'ready' })
