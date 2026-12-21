// Between DOM ranges and the string-list places of textAnchor.ts. Needs a DOM.
import { findQuote, type Span, type TextQuote } from './textAnchor';

/** The text nodes of an element, in document order (no scripts or style sheets). */
export function textNodes(root: Node): Text[] {
	const doc = root.ownerDocument ?? (root as Document);
	const walker = doc.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
		acceptNode: (node) =>
			/^(script|style)$/i.test(node.parentElement?.localName ?? '')
				? NodeFilter.FILTER_REJECT
				: NodeFilter.FILTER_ACCEPT
	});
	const nodes: Text[] = [];
	for (let node = walker.nextNode(); node; node = walker.nextNode()) nodes.push(node as Text);
	return nodes;
}

export const textsOf = (nodes: readonly Text[]) => nodes.map((n) => n.data);

/** The span of a range among `nodes`, or null when it holds none of their text. */
export function spanOfRange(nodes: readonly Text[], range: Range): Span | null {
	let span: Span | null = null;
	for (let i = 0; i < nodes.length; i += 1) {
		const node = nodes[i];
		if (!range.intersectsNode(node)) continue;
		const from = node === range.startContainer ? range.startOffset : 0;
		const to = node === range.endContainer ? range.endOffset : node.data.length;
		if (to <= from && !range.collapsed) continue;
		span ??= { startIndex: i, startOffset: from, endIndex: i, endOffset: from };
		span.endIndex = i;
		span.endOffset = range.collapsed ? from : to;
		if (range.collapsed) break;
	}
	return span;
}

export function rangeOfSpan(nodes: readonly Text[], span: Span): Range {
	const range = nodes[span.startIndex].ownerDocument.createRange();
	range.setStart(nodes[span.startIndex], span.startOffset);
	range.setEnd(nodes[span.endIndex], span.endOffset);
	return range;
}

/** The range of a quoted passage inside `root`, or null. */
export function rangeOfQuote(
	root: Node,
	quote: Partial<TextQuote>,
	progression?: number
): Range | null {
	const nodes = textNodes(root);
	const span = findQuote(textsOf(nodes), quote, progression);
	return span ? rangeOfSpan(nodes, span) : null;
}
