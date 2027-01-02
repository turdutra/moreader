// The page of the WebView reader for MOBI, AZW3 and FB2 (ADR 0013). It is the Android twin of
// web/src/lib/reader/epub.ts: foliate-js renders the book, this file wires it to the app.
//
// The app talks to it with `window.moreader.<command>(json)` (evaluateJavascript on the main
// frame) and hears back through `window.moreaderHost.postMessage(text)` (an androidx.webkit web
// message listener, restricted to this origin; the app ignores messages from other frames).
// The book is a same-origin file the app downloaded with its own HTTP client: this page never
// reaches the network, and neither can the book (CSP + the app's request policy).
import '../foliate/view.js'
import { Overlayer } from '../foliate/overlayer.js'
import { isMarkupType, sanitizeMarkup } from './sanitize.js'
import { contextOf, findQuote, sentencesOf } from './marks.js'
import { noteBehind } from './notes.js'

const host = document.getElementById('host')
// The sentence for a chapter that cannot be cleaned; `open` brings it in the app's language.
let note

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

// Reader 2 (ADR 0020): the highlights to draw, what is drawn (by CFI), the selection, search and speech.
let marks = []
const drawn = new Map()
let selected = false
let searching = -1
const SPEECH_KEY = 'moreader-speech'
const FOUND_COLOR = '#ff8a00'
const MAX_HITS = 500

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

const languageOf = book => {
  const l = book.metadata?.language
  return (Array.isArray(l) ? l[0] : l) ?? null
}

const titleOf = book => {
  const t = book.metadata?.title
  if (typeof t === 'string') return t
  if (t && typeof t === 'object') return Object.values(t)[0] ?? ''
  return ''
}

const sectionId = index => String(view?.book.sections[index]?.id ?? '')

function reportSelection(doc, index) {
  const selection = doc.defaultView?.getSelection()
  const text = selection && !selection.isCollapsed ? selection.toString() : ''
  if (!text.trim()) {
    if (selected) {
      selected = false
      post({ type: 'selection-cleared' })
    }
    return
  }
  const range = selection.getRangeAt(0)
  const context = contextOf(doc, range)
  const frame = doc.defaultView.frameElement
  const rect = range.getBoundingClientRect()
  const area = host.getBoundingClientRect()
  const middle = (frame?.getBoundingClientRect().top ?? 0) + rect.top + rect.height / 2 - area.top
  const fraction = view.lastLocation?.fraction
  selected = true
  post({
    type: 'selection',
    text: text.slice(0, 8000),
    before: context.before,
    after: context.after,
    cfi: view.getCFI(index, range),
    href: sectionId(index),
    progression: context.progression,
    fraction: Number.isFinite(fraction) ? Math.min(1, Math.max(0, fraction)) : 0,
    title: view.lastLocation?.tocItem?.label?.slice(0, 200) ?? null,
    lowerHalf: middle > area.height / 2,
  })
}

// The highlight under a point of the chapter, if any.
function markAt(doc, x, y) {
  for (const entry of Array.from(drawn.values()).reverse()) {
    if (entry.doc !== doc) continue
    for (const r of entry.range.getClientRects()) {
      if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) return entry.id
    }
  }
  return null
}

const contents = () => view?.renderer?.getContents() ?? []

// Draws the highlights of the chapters on screen. A mark without a CFI (made by another client) is found by
// its words, and then remembered by the CFI that gives.
function drawMarks() {
  if (!view) return
  const wanted = new Set()
  for (const { doc, index, overlayer } of contents()) {
    if (!doc || !overlayer) continue
    for (const mark of marks) {
      try {
        if (mark.cfi) {
          const resolved = view.resolveCFI(mark.cfi)
          if (resolved.index !== index) continue
          const range = resolved.anchor(doc)
          overlayer.add(mark.cfi, range, Overlayer.highlight, { color: mark.color })
          drawn.set(mark.cfi, { id: mark.id, doc, range, overlayer })
          wanted.add(mark.cfi)
        } else {
          if (sectionId(index) !== mark.href) continue
          const range = findQuote(doc, mark, mark.progression)
          if (!range) continue
          const key = view.getCFI(index, range)
          overlayer.add(key, range, Overlayer.highlight, { color: mark.color })
          drawn.set(key, { id: mark.id, doc, range, overlayer })
          wanted.add(key)
        }
      } catch (e) {
        console.warn('Cannot draw a highlight', e)
      }
    }
  }
  for (const [key, entry] of drawn) {
    if (wanted.has(key)) continue
    entry.overlayer.remove(key)
    drawn.delete(key)
  }
}

function setMarks(list) {
  const colour = /^#[0-9a-f]{6}$/
  marks = (Array.isArray(list) ? list : []).filter(m => m && typeof m.id === 'string' && colour.test(m.color))
  drawMarks()
}

async function search({ request, query }) {
  searching = request
  let count = 0
  let failed = false
  try {
    for await (const result of view.search({ query, draw: Overlayer.outline, drawOptions: { color: FOUND_COLOR } })) {
      if (searching !== request) return
      if (!result?.subitems) continue
      const results = result.subitems.slice(0, MAX_HITS - count).map(item => ({
        cfi: item.cfi,
        before: String(item.excerpt?.pre ?? '').slice(-400),
        match: String(item.excerpt?.match ?? '').slice(0, 800),
        after: String(item.excerpt?.post ?? '').slice(0, 400),
        chapter: result.label ? String(result.label).slice(0, 200) : null,
      }))
      count += results.length
      if (results.length) post({ type: 'search-results', request, results })
      if (count >= MAX_HITS) break
    }
  } catch (e) {
    console.warn('Search failed', e)
    failed = true
  }
  if (searching === request) post({ type: 'search-done', request, failed })
}

function clearSearch() {
  searching = -1
  view?.clearSearch()
}

// --- reading aloud: foliate's TTS cuts the chapter into blocks and sentences; the app speaks them ---

function highlightSpoken(range) {
  const current = contents().find(c => c.doc === range.startContainer.ownerDocument)
  view.renderer.scrollToAnchor(range, false)
  current?.overlayer?.add(SPEECH_KEY, range, Overlayer.highlight, { color: FOUND_COLOR })
}

const initSpeech = () => view.initTTS('sentence', highlightSpoken)

const speechIndex = () => contents().find(c => c.doc === view.tts?.doc)?.index ?? contents()[0]?.index ?? 0

// The next block with something to say, going on into the following chapters. [] at the end of the book.
async function nextSentences(ssml) {
  let sentences = sentencesOf(ssml)
  while (!sentences.length) {
    if (ssml) {
      ssml = view.tts.next()
    } else {
      const next = speechIndex() + 1
      if (next >= view.book.sections.length) return []
      await view.renderer.goTo({ index: next })
      await initSpeech()
      // A chapter that cannot be shown ends it here, rather than going round for ever.
      if (speechIndex() !== next) return []
      ssml = view.tts.start()
    }
    sentences = sentencesOf(ssml)
  }
  return sentences
}

async function ttsStart(request) {
  try {
    await initSpeech()
    let ssml
    try {
      const range = view.lastLocation?.range
      ssml = range ? view.tts.from(range) : view.tts.start()
    } catch {
      ssml = view.tts.start()
    }
    post({ type: 'tts-block', request, sentences: await nextSentences(ssml) })
  } catch (e) {
    console.warn('Cannot read aloud', e)
    post({ type: 'tts-block', request, sentences: [] })
  }
}

async function ttsNext(request) {
  try {
    post({ type: 'tts-block', request, sentences: await nextSentences(view.tts.next()) })
  } catch (e) {
    console.warn('Cannot read on', e)
    post({ type: 'tts-block', request, sentences: [] })
  }
}

async function ttsPrevious(request) {
  try {
    let ssml = view.tts.prev()
    if (!ssml) {
      const previous = speechIndex() - 1
      if (previous >= 0) {
        await view.renderer.goTo({ index: previous })
        await initSpeech()
      }
      ssml = view.tts.start()
    }
    post({ type: 'tts-block', request, sentences: await nextSentences(ssml) })
  } catch (e) {
    console.warn('Cannot go back', e)
    post({ type: 'tts-block', request, sentences: [] })
  }
}

function ttsStop() {
  for (const { overlayer } of contents()) overlayer?.remove(SPEECH_KEY)
  if (view) view.tts = null
}

function onSectionLoaded(doc, index) {
  let timer = 0
  let tappedWithSelection = false
  doc.addEventListener('selectionchange', () => {
    clearTimeout(timer)
    timer = setTimeout(() => reportSelection(doc, index), 200)
  })
  const language = view?.book && languageOf(view.book)
  if (language && !doc.documentElement.getAttribute('lang')) doc.documentElement.setAttribute('lang', language)
  doc.addEventListener('pointerdown', () => {
    tappedWithSelection = !(doc.defaultView?.getSelection()?.isCollapsed ?? true)
  })
  // The overlay of a chapter is made after it loads.
  setTimeout(drawMarks, 0)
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
    // A tap that dropped a selection does nothing else; a tap on a highlight opens it.
    if (tappedWithSelection) return
    const mark = markAt(doc, event.clientX, event.clientY)
    if (mark) {
      post({ type: 'mark-tap', id: mark })
      return
    }
    const frame = doc.defaultView?.frameElement
    if (!frame) return
    const x = frame.getBoundingClientRect().left + event.clientX - host.getBoundingClientRect().left
    const page = host.getBoundingClientRect().width
    const action = actionForTap(x, page)
    // A picture opens large; one that fills the page still turns it from its outer quarters (a cover).
    const img = event.target?.closest?.('img')
    const box = img?.getBoundingClientRect()
    if (box && box.width >= MIN_PICTURE && box.height >= MIN_PICTURE
      && (action === 'toggle-chrome' || page <= 0 || box.width / page < 0.8)) {
      void reportPicture(img)
      return
    }
    post({ type: 'action', action })
  })
}

// A picture smaller than this either way is decoration: a tap on it turns the page (CSS px are about dp).
const MIN_PICTURE = 48
const MAX_PICTURE = 32 * 1024 * 1024

async function bytesOf(src) {
  // The page's policy does not let `fetch` read `data:` addresses (FB2 pictures are such).
  if (src.startsWith('data:')) {
    const comma = src.indexOf(',')
    if (comma < 0 || !src.slice(0, comma).endsWith(';base64')) return null
    return Uint8Array.from(atob(src.slice(comma + 1).replace(/\s/g, '')), c => c.charCodeAt(0))
  }
  if (!src.startsWith('blob:')) return null
  return new Uint8Array(await (await fetch(src)).arrayBuffer())
}

// Which picture was tapped, told by its size and hash: the app reads it from the book itself.
async function reportPicture(img) {
  try {
    const bytes = await bytesOf(img.currentSrc || img.src)
    if (!bytes || !bytes.length || bytes.length > MAX_PICTURE) return
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
    const sha256 = Array.from(digest, b => b.toString(16).padStart(2, '0')).join('')
    post({ type: 'picture', size: bytes.length, sha256, alt: img.getAttribute('alt')?.slice(0, 500) || null })
  } catch (e) {
    console.warn('Cannot show the picture', e)
  }
}

// The footnote or endnote behind a link, read from its chapter: shown now, or parsed for this.
async function noteOf(a, href) {
  const doc = a.ownerDocument
  const from = contents().find(c => c.doc === doc)?.index
  if (from === undefined) return null
  try {
    const at = await view.book.resolveHref(href)
    if (!at || typeof at.anchor !== 'function') return null
    const there = at.index === from ? doc : await view.book.sections[at.index]?.createDocument?.()
    const target = there && at.anchor(there)
    if (target?.nodeType !== 1) return null
    const after = at.index === from
      ? (a.compareDocumentPosition(target) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0
      : at.index > from
    return noteBehind(a, target, after)
  } catch (e) {
    console.warn('Cannot read the note of a link', e)
    return null
  }
}

let pressed = null

// The app shows the note, or goes there and keeps the way back.
async function onLink({ a, href }) {
  pressed = a
  const found = await noteOf(a, href)
  if (pressed !== a) return
  post({ type: 'link', href: String(href), note: found?.text ?? null, hidden: found?.hidden ?? false })
}

// For timing what is read: the screen's share of its chapter, the chapter's place in the book and the words shown.
function screenOf(v, index, size) {
  const r = v.renderer
  const sections = v.getSectionFractions()
  const text = v.lastLocation?.range?.toString()
  return {
    screenSize: size ?? (r.size && r.viewSize ? r.size / r.viewSize : null),
    sectionStart: sections[index] ?? null,
    sectionEnd: sections[index + 1] ?? null,
    words: text ? text.split(/\s+/).filter(Boolean).length : null,
    scrolled: !!r.scrolled,
  }
}

function relocation(v, sectionFraction, loc, size) {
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
    ...screenOf(v, index, size),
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

// An error the app words in its own language (`code`); `message` is for the log.
const failure = (code, message, detail = '') => Object.assign(new Error(message), { code, detail })

async function open({ url, fileName, mimeType, restore: target, settings, unsafeNote }) {
  if (unsafeNote) note = unsafeNote
  try {
    let response
    try {
      response = await fetch(url)
    } catch {
      throw failure('unreadable', 'Cannot read the book file.')
    }
    if (!response.ok) throw failure('unavailable', 'The book file is not available.', response.status)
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
      throw failure('cannot-open', 'Cannot open this book.', e instanceof Error ? e.message : '')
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
      detail.data = Promise.resolve(detail.data).then(data => (typeof data === 'string' ? sanitizeMarkup(data, type, note) : data))
    })

    v.addEventListener('load', event => onSectionLoaded(event.detail.doc, event.detail.index))
    v.addEventListener('create-overlay', () => setTimeout(drawMarks, 0))
    v.addEventListener('external-link', event => {
      event.preventDefault()
      post({ type: 'external', url: String(event.detail.href_ ?? '') })
    })
    v.addEventListener('link', event => {
      event.preventDefault()
      void onLink(event.detail)
    })
    // foliate's own `relocate` has the position in the whole book but not inside the chapter; the
    // renderer's has the chapter fraction. The view's handler runs first, so `lastLocation` is current.
    v.renderer.addEventListener('relocate', event => {
      const loc = v.lastLocation
      if (loc) post(relocation(v, event.detail.fraction, loc, event.detail.size))
    })

    apply(settings)
    post({ type: 'opened', title: titleOf(book), toc: toToc(book.toc), rtl, fixedLayout: fixed, language: languageOf(book) })
    await restore(target)
  } catch (e) {
    post({
      type: 'error',
      message: e instanceof Error ? e.message : 'Cannot open this book.',
      code: e?.code,
      detail: String(e?.detail ?? ''),
    })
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
  setMarks,
  goToCfi: cfi => view?.goTo(cfi),
  clearSelection: () => view?.deselect(),
  search: request => view && search(request),
  clearSearch,
  ttsStart: request => view && ttsStart(request),
  ttsNext: request => view && ttsNext(request),
  ttsPrevious: request => view && ttsPrevious(request),
  ttsMark: id => view?.tts?.setMark(id),
  ttsStop,
}
window.addEventListener('error', event => post({ type: 'error', message: String(event.message ?? 'error') }))
post({ type: 'ready' })
