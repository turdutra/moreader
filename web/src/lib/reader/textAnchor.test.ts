import { describe, expect, it } from 'vitest';
import { findQuote, quoteOf, sameText } from './textAnchor';
import { placePopover } from './popover';

const strs = ['The old man kicked ', 'the', ' bucket. ', 'Later he kicked the bucket again.'];
const cut = (span: ReturnType<typeof findQuote>) => {
	if (!span) return null;
	const all = strs.join('');
	const at = (i: number, o: number) => strs.slice(0, i).join('').length + o;
	return all.slice(at(span.startIndex, span.startOffset), at(span.endIndex, span.endOffset));
};

describe('quoting a passage and finding it again', () => {
	it('quotes with context across text nodes', () => {
		const q = quoteOf(strs, { startIndex: 0, startOffset: 12, endIndex: 2, endOffset: 7 }, 8);
		expect(q.highlight).toBe('kicked the bucket');
		expect(q.before).toBe('old man ');
		expect(q.after).toBe('. Later ');
		expect(q.progression).toBeCloseTo(12 / strs.join('').length);
	});

	it('finds the occurrence whose context fits', () => {
		const first = findQuote(strs, { highlight: 'kicked the bucket', before: 'old man ' });
		expect(first).toMatchObject({ startIndex: 0, startOffset: 12, endIndex: 2, endOffset: 7 });
		const second = findQuote(strs, { highlight: 'kicked the bucket', after: ' again' });
		expect(second?.startIndex).toBe(3);
		expect(cut(second)).toBe('kicked the bucket');
	});

	it('uses the place in the chapter when the context does not decide', () => {
		expect(findQuote(strs, { highlight: 'bucket' }, 0.9)?.startIndex).toBe(3);
		expect(findQuote(strs, { highlight: 'bucket' }, 0)?.startIndex).toBe(2);
	});

	it('ignores how white space was written, and says when the text is gone', () => {
		expect(cut(findQuote(strs, { highlight: 'kicked\nthe   bucket' }))).toBe('kicked the bucket');
		expect(findQuote(strs, { highlight: 'spade' })).toBeNull();
		expect(findQuote(strs, {})).toBeNull();
		expect(sameText('a\n b', 'ab')).toBe(true);
	});
});

describe('where the popup goes', () => {
	const stage = { width: 800, height: 600 };
	it('sits under the selection, centred and inside the stage', () => {
		const p = placePopover({ left: 380, top: 100, width: 40, height: 20 }, stage, 300);
		expect(p).toMatchObject({ left: 250, top: 130 });
		expect(p.maxHeight).toBe(462);
		expect(placePopover({ left: 0, top: 100, width: 10, height: 20 }, stage, 300).left).toBe(8);
		expect(placePopover({ left: 790, top: 100, width: 10, height: 20 }, stage, 300).left).toBe(492);
	});

	it('goes over a selection near the bottom', () => {
		const p = placePopover({ left: 100, top: 550, width: 40, height: 20 }, stage, 300);
		expect(p.top).toBeUndefined();
		expect(p.bottom).toBe(60);
	});
});
