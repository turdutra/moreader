// Finding places in a chapter (ADR 0020): the text around a selection, and a highlight made by another
// client, which has no CFI but the words and what surrounds them. White space is ignored when matching:
// clients join paragraphs and lines differently (the same rule as the web client's textAnchor.ts).

export const CONTEXT_CHARS = 64

const textNodes = doc => {
  const walker = doc.createTreeWalker(doc.body ?? doc.documentElement, 0x4 /* SHOW_TEXT */)
  const nodes = []
  for (let node = walker.nextNode(); node; node = walker.nextNode()) nodes.push(node)
  return nodes
}

// The text of the chapter without white space, and for each of its characters the node and offset.
const squeeze = nodes => {
  let text = ''
  const at = []
  nodes.forEach(node => {
    const s = node.nodeValue ?? ''
    for (let offset = 0; offset < s.length; offset += 1) {
      if (/\s/.test(s[offset])) continue
      text += s[offset]
      at.push([node, offset])
    }
  })
  return { text, at }
}

const strip = s => (typeof s === 'string' ? s : '').replace(/\s+/g, '')

const sharedSuffix = (a, b) => {
  let n = 0
  while (n < a.length && n < b.length && a[a.length - 1 - n] === b[b.length - 1 - n]) n += 1
  return n
}

const sharedPrefix = (a, b) => {
  let n = 0
  while (n < a.length && n < b.length && a[n] === b[n]) n += 1
  return n
}

// The range of `quote.highlight` in the chapter: of the places where it occurs the one whose context fits
// best, then the one nearest to `progression`. Null when the words are not there.
export function findQuote(doc, quote, progression) {
  const needle = strip(quote.highlight)
  if (!needle) return null
  const { text, at } = squeeze(textNodes(doc))
  const before = strip(quote.before)
  const after = strip(quote.after)
  const wanted = typeof progression === 'number' ? progression * text.length : 0
  let best = null
  for (let i = text.indexOf(needle); i !== -1; i = text.indexOf(needle, i + 1)) {
    const score = sharedSuffix(text.slice(Math.max(0, i - before.length), i), before) +
      sharedPrefix(text.slice(i + needle.length, i + needle.length + after.length), after)
    const off = Math.abs(i - wanted)
    if (!best || score > best.score || (score === best.score && off < best.off)) best = { index: i, score, off }
  }
  if (!best) return null
  const [startNode, startOffset] = at[best.index]
  const [endNode, endOffset] = at[best.index + needle.length - 1]
  const range = doc.createRange()
  range.setStart(startNode, startOffset)
  range.setEnd(endNode, endOffset + 1)
  return range
}

// What surrounds a selection: a little text before and after, and where in the chapter it starts (0 to 1).
export function contextOf(doc, range) {
  const root = doc.body ?? doc.documentElement
  const before = doc.createRange()
  before.selectNodeContents(root)
  before.setEnd(range.startContainer, range.startOffset)
  const after = doc.createRange()
  after.selectNodeContents(root)
  after.setStart(range.endContainer, range.endOffset)
  const head = before.toString()
  const total = root.textContent?.length ?? 0
  return {
    before: head.slice(-CONTEXT_CHARS),
    after: after.toString().slice(0, CONTEXT_CHARS),
    progression: total > 0 ? Math.min(1, head.length / total) : 0,
  }
}

// The sentences of a block of foliate's TTS (SSML with a <mark name> before each).
export function sentencesOf(ssml) {
  if (!ssml) return []
  const doc = new DOMParser().parseFromString(ssml, 'application/xml')
  const sentences = []
  const visit = node => {
    if (node.nodeType === 1 && node.localName === 'mark') {
      sentences.push({ id: String(node.getAttribute('name') ?? ''), text: '' })
    } else if (node.nodeType === 3 || node.nodeType === 4) {
      if (sentences.length) sentences[sentences.length - 1].text += node.nodeValue
    }
    for (let child = node.firstChild; child; child = child.nextSibling) visit(child)
  }
  visit(doc.documentElement)
  return sentences
    .map(s => ({ id: s.id, text: s.text.replace(/\s+/g, ' ').trim().slice(0, 8000) }))
    .filter(s => /^[0-9]{1,6}$/.test(s.id) && s.text)
    .slice(0, 2000)
}
