// Book content is untrusted. This is the JavaScript twin of web/src/lib/reader/sanitize.ts (same
// rules, same fail-closed behaviour) and of MarkupSanitizer.kt; SanitizerParityTest pins that the
// lists below are the same in all three. The page's CSP is the first layer (script-src 'self');
// this strips whatever could run or load from the network before a chapter is shown (ADR 0013).

export const FORBIDDEN_ELEMENTS = [
  'script', 'iframe', 'frame', 'frameset', 'embed', 'object', 'applet', 'base', 'foreignobject', 'form',
]

export const FORBIDDEN_LINK_RELS = [
  'import', 'preload', 'prefetch', 'prerender', 'modulepreload', 'dns-prefetch', 'preconnect',
]

export const URL_ATTRIBUTES = ['href', 'src', 'xlink:href', 'action', 'formaction', 'data', 'poster']

export const FORBIDDEN_ATTRIBUTES = ['formaction', 'srcdoc']

export function isMarkupType(type) {
  return type === 'application/xhtml+xml' || type === 'text/html'
    || type === 'image/svg+xml' || type === 'application/xml'
}

// `type` as a browser reads it, without parameters and capitals, when it is one of markup.
export function markupType(type) {
  const bare = (type ?? '').split(';')[0].trim().toLowerCase()
  return isMarkupType(bare) || bare === 'text/xml' ? bare : null
}

export const isEventHandlerAttribute = name => /^on/i.test(name.trim())

export function isScriptUrl(value) {
  if (!value) return false
  // Browsers drop tabs/newlines and leading control characters inside the scheme.
  const compact = value.replace(/[\u0000- ]+/g, '').toLowerCase()
  return compact.startsWith('javascript:') || compact.startsWith('vbscript:')
}

const attr = (el, name) => (el.getAttribute(name) ?? '').trim()
// The prefix of XLink is the book's to choose: the rules go by what stands behind it.
const withoutPrefix = name => name.slice(name.lastIndexOf(':') + 1).toLowerCase()
const hrefsOf = el => Array.from(el.attributes)
  .filter(a => withoutPrefix(a.name) === 'href')
  .map(a => a.value.trim())

export function isForbiddenElement(el) {
  const name = el.localName.toLowerCase()
  if (FORBIDDEN_ELEMENTS.includes(name)) return true
  switch (name) {
    case 'meta':
      return attr(el, 'http-equiv').toLowerCase() === 'refresh'
    case 'link':
      return attr(el, 'rel').toLowerCase().split(/\s+/).some(rel => FORBIDDEN_LINK_RELS.includes(rel))
    case 'use':
      return hrefsOf(el).some(href => !href.startsWith('#'))
    case 'animate':
    case 'set':
    case 'animatetransform':
    case 'animatemotion': {
      const bare = withoutPrefix(attr(el, 'attributeName'))
      return bare === 'href' || bare.startsWith('on')
    }
    default:
      return false
  }
}

export function stripActiveAttributes(el) {
  for (const attribute of Array.from(el.attributes)) {
    const name = attribute.name.toLowerCase()
    if (isEventHandlerAttribute(name) || FORBIDDEN_ATTRIBUTES.includes(name)) {
      el.removeAttribute(attribute.name)
    } else if (URL_ATTRIBUTES.includes(withoutPrefix(name)) && isScriptUrl(attribute.value)) {
      el.removeAttribute(attribute.name)
    }
  }
}

export function stripActiveContent(doc) {
  // A static list: removing an element also detaches its children, which is harmless.
  for (const el of Array.from(doc.querySelectorAll('*'))) {
    if (isForbiddenElement(el)) el.remove()
    else stripActiveAttributes(el)
  }
}

export function placeholderFor(type, sentence = 'This section could not be displayed safely.') {
  const note = String(sentence).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
  if (type === 'image/svg+xml') return '<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>'
  if (type === 'text/html') return `<!DOCTYPE html><html><body><p>${note}</p></body></html>`
  return `<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>Unsafe section</title></head><body><p>${note}</p></body></html>`
}

// Parse, clean and serialise a chapter. Fails closed: markup that does not parse is replaced by
// placeholderFor(type), never passed on as it is.
export function sanitizeMarkup(source, type, note) {
  if (typeof DOMParser === 'undefined') return placeholderFor(type, note)
  try {
    const doc = new DOMParser().parseFromString(source, type)
    if (doc.querySelector('parsererror')) return placeholderFor(type, note)
    stripActiveContent(doc)
    return new XMLSerializer().serializeToString(doc)
  } catch {
    return placeholderFor(type, note)
  }
}

// Have every chapter of a book cleaned before it is shown or searched, whatever its format: `cleanBook` of the web client.
// Scripts are not even loaded.
export function cleanBook(book, note) {
  const target = book.transformTarget
  target?.addEventListener('load', ({ detail }) => {
    if (detail.isScript) detail.allow = false
  })
  // The pages of an EPUB are shown in a frame whatever the book says they are.
  const pages = new Set(book.sections.map(s => String(s.id)))
  const isPage = name => name !== undefined && pages.has(name)
  target?.addEventListener('data', ({ detail }) => {
    const type = markupType(detail.type)
      ?? (isPage(detail.name) && !/^image\//i.test(detail.type ?? '') ? 'text/html' : null)
    if (!type) return
    detail.type = type
    // foliate hands over text, or for a type it does not know the file.
    detail.data = Promise.resolve(detail.data).then(async data =>
      sanitizeMarkup(data instanceof Blob ? await data.text() : String(data ?? ''), type, note))
  })

  // MOBI and AZW3 write the chapter that is shown with this, and say nothing of it above. FB2 has neither: foliate builds
  // its pages itself.
  const serializer = book.serializer
  if (serializer) {
    book.serializer = {
      serializeToString(doc) {
        stripActiveContent(doc)
        return serializer.serializeToString(doc)
      },
    }
  }

  // Search and the notes read their own parse of a chapter: cleaned like the shown one, so that the places (CFIs) found in
  // it are the places on screen.
  for (const section of book.sections) {
    const create = section.createDocument?.bind(section)
    if (!create) continue
    section.createDocument = async () => {
      const doc = await create()
      stripActiveContent(doc)
      return doc
    }
  }
}
