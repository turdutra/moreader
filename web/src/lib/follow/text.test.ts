import { describe, expect, it } from 'vitest';
import { chapterText, domSpan, locateSentence, offsetIn, type TreeNode } from './text';

const text = (data: string): TreeNode & { data: string } => ({
	nodeType: 3,
	childNodes: [],
	data
});
const el = (localName: string, ...childNodes: TreeNode[]): TreeNode => ({
	nodeType: 1,
	localName,
	childNodes
});
const joined = (body: TreeNode) => chapterText(body).chars.join('');

// The same rules as `domain::xpointer::Chapter` on the server.
describe('the text of a chapter, as the server counts it', () => {
	it('leaves out blanks between blocks and keeps those between inline elements', () => {
		const body = el(
			'body',
			text('\n  '),
			el('h1', text('One')),
			text('\n  '),
			el('p', text('Two '), el('em', text('a')), text(' '), el('em', text('b'))),
			text('\n')
		);
		expect(joined(body)).toBe('OneTwo a b');
	});

	it('collapses white space in each text, not in pre, and not the no-break space', () => {
		const body = el('body', el('p', text('a \n\t b\u00a0 c')), el('pre', text('d  e')));
		expect(joined(body)).toBe('a b\u00a0 cd  e');
	});

	it('is silent in script and style, and counts code points', () => {
		const body = el(
			'body',
			el('style', text('p {}')),
			el('p', text('𝔸b')),
			el('script', text('x()'))
		);
		expect(chapterText(body).chars).toEqual(['𝔸', 'b']);
	});

	it('turns offsets into places of the DOM and back', () => {
		const first = text('𝔸   bc ');
		const second = text('de');
		const chapter = chapterText<TreeNode>(el('body', el('p', first, el('i', second))));
		expect(chapter.chars.join('')).toBe('𝔸 bc de');
		// "bc d": from the b in the first node to after the d in the second.
		expect(domSpan(chapter, 2, 6)).toEqual({
			start: first,
			startOffset: 5,
			end: second,
			endOffset: 1
		});
		expect(domSpan(chapter, 0, 1)).toMatchObject({ startOffset: 0, endOffset: 2 });
		expect(offsetIn(chapter.pieces[0], 5)).toBe(2);
		expect(offsetIn(chapter.pieces[1], 1)).toBe(6);
		expect(domSpan(chapter, 7, 9)).toBeNull();
	});
});

describe('finding a sentence of the server', () => {
	const chapter = chapterText(
		el('body', el('p', text('Yes. It was a bright cold day in April. ')), el('p', text('Yes.')))
	);
	const at = (offset: number, words: string) =>
		locateSentence(chapter, { offset, length: Array.from(words).length, text: words });
	const cut = (span: { from: number; to: number } | null) =>
		span && chapter.chars.slice(span.from, span.to).join('');

	it('is at its offset when the words agree', () => {
		expect(at(5, 'It was a bright cold day in April.')).toEqual({ from: 5, to: 39 });
	});

	it('is searched near the offset when they do not, white space ignored', () => {
		const found = at(20, 'It  was a bright cold day in April.');
		expect(cut(found)).toBe('It was a bright cold day in April.');
	});

	it('takes the nearest of several', () => {
		expect(at(38, 'Yes.')).toEqual({ from: 40, to: 44 });
		expect(at(1, 'Yes.')).toEqual({ from: 0, to: 4 });
	});

	it('is not there at all: no mark rather than a wrong one', () => {
		expect(at(5, 'It was a dark and stormy night.')).toBeNull();
		// Short words are everywhere: only near their offset.
		expect(at(5000, 'Yes.')).toBeNull();
	});
});
