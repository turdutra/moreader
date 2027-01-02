// Footnotes and endnotes: the JavaScript twin of web/src/lib/reader/notes.ts (the comments are there).
// web/src/lib/reader/notes.test.ts runs its cases on both files. Only the words of a note are taken:
// the app shows them outside this page.

const REFERENCE = ['noteref', 'doc-noteref']
const NOTE = ['footnote', 'endnote', 'rearnote', 'note', 'doc-footnote', 'doc-endnote']
const BACK = ['backlink', 'doc-backlink', 'referrer']
const HEADING = ['h1', 'h2', 'h3', 'h4', 'h5', 'h6']
const INLINE = ['a', 'span', 'sup', 'sub', 'em', 'strong', 'i', 'b', 'small', 'big', 'font']
const CONTAINER = ['body', 'div', 'section', 'article']
const BLOCK = [
  ...HEADING,
  ...CONTAINER,
  ...['address', 'aside', 'blockquote', 'dd', 'dl', 'dt', 'figcaption', 'figure', 'footer'],
  ...['header', 'hr', 'li', 'ol', 'p', 'pre', 'table', 'tr', 'ul']
]
const SILENT = ['script', 'style', 'template', 'head']

/** "[3]", "(3)" or a sign: a reference even when it is not raised. */
const SIGN = /^(\[\d{1,4}\]|\(\d{1,4}\)|[*†‡§¶]{1,4})$/u
/** A link of only these leads back to the text. */
const ARROWS = /^(?:[\s↩↑⤴⬆←^[\]]|\uFE0E|\uFE0F)+$/u
/** Longer than this it is only a note if the book says so. */
const MAX_GUESSED = 1500
const MAX_NOTE = 8000

function kinds(el) {
  const said = `${el.getAttribute('epub:type') ?? ''} ${el.getAttribute('role') ?? ''}`
  return said.toLowerCase().split(/\s+/)
}

const isKind = (el, wanted) => kinds(el).some((k) => wanted.includes(k))

const words = (el) => (el.textContent ?? '').replace(/\s+/g, ' ').trim()

/** A short, raised link ("text¹"), or one that is written like a reference. */
function looksLikeReference(a) {
  const label = words(a)
  if (label === '' || label.length > 6) return false
  if (SIGN.test(label)) return true
  for (let el = a; el && INLINE.includes(el.localName); el = el.parentElement) {
    if (el.localName === 'sup') return true
  }
  const inside = Array.from(a.children)
  return inside.length === 1 && inside[0].localName === 'sup' && words(inside[0]) === label
}

/** The note around the target, when the book marks it as one. */
function markedNote(target) {
  for (let el = target; el; el = el.parentElement) {
    if (isKind(el, NOTE)) return el
  }
  return null
}

/** The paragraph (list item, section) the target is in, or that it stands in front of. */
function blockOf(target) {
  let el = target
  while (INLINE.includes(el.localName) && el.parentElement) {
    const next = el.nextElementSibling
    if (
      next &&
      words(el) === '' &&
      CONTAINER.includes(el.parentElement.localName) &&
      !INLINE.includes(next.localName)
    ) {
      return next
    }
    el = el.parentElement
  }
  return el
}

function read(node, out) {
  if (node.nodeType === 3 || node.nodeType === 4) {
    out.push(node.data.replace(/\s+/g, ' '))
    return
  }
  if (node.nodeType !== 1) return
  const el = node
  const name = el.localName
  if (SILENT.includes(name) || isKind(el, BACK)) return
  if (name === 'a' && ARROWS.test(el.textContent ?? '')) return
  const breaks = name === 'br' || BLOCK.includes(name)
  if (breaks) out.push('\n')
  for (const child of Array.from(el.childNodes)) read(child, out)
  if (breaks) out.push('\n')
}

function textOf(el) {
  const out = []
  read(el, out)
  return out
    .join('')
    .split('\n')
    .map((line) => line.replace(/\s+/g, ' ').trim())
    .filter((line) => line !== '')
    .join('\n')
}

/** Something to read, not only the number of the note. */
const says = (text) => /\p{L}{2}/u.test(text)

/**
 * The note behind the link `a`, or null when it leads somewhere else (a chapter, back to the text).
 * `target` is what the link points at; `after` says that it comes later in the book than the link,
 * as notes do: without marks from the book, a link backwards is a way back.
 */
export function noteBehind(a, target, after) {
  if (isKind(a, BACK)) return null
  const marked = markedNote(target)
  const sure = marked !== null || isKind(a, REFERENCE)
  if (!sure && !(after && looksLikeReference(a))) return null
  const block = marked ?? blockOf(target)
  if (!sure && HEADING.includes(block.localName)) return null
  let text = textOf(block)
  // The number alone in its paragraph: the note is in the next one.
  if (!says(text) && !marked && block.nextElementSibling) {
    text = [text, textOf(block.nextElementSibling)].filter((t) => t !== '').join('\n')
  }
  if (text === '') return null
  const hidden = block.localName === 'aside' && isKind(block, ['footnote'])
  if (!hidden && (!says(text) || text.length > (sure ? MAX_NOTE : MAX_GUESSED))) return null
  return { text, hidden }
}
