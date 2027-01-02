import { describe, expect, it } from 'vitest';
import { MAX_SENTENCE, sentenceAround } from './sentence';

describe('sentenceAround', () => {
	it('takes the sentence of the word, not its neighbours', () => {
		expect(sentenceAround('It rained. The ', 'spice', ' must flow. Then it stopped.', 'en')).toBe(
			'The spice must flow.'
		);
		expect(sentenceAround('', 'Start', ' here. And there.')).toBe('Start here.');
		expect(sentenceAround('One. Two and ', 'last', '')).toBe('Two and last');
	});

	it('does not end a sentence at a line break of the markup', () => {
		expect(sentenceAround('The\n\tspice of the ', 'old', '\nworld. No.', 'en')).toBe(
			'The spice of the old world.'
		);
	});

	it('keeps both sentences of a selection that spans them', () => {
		expect(sentenceAround('A b. C ', 'd. E', ' f. G.', 'en')).toBe('C d. E f.');
	});

	it('cuts a sentence without end at 1,000 characters, around the word', () => {
		const cut = sentenceAround('word '.repeat(500), 'needle', ' more'.repeat(500), 'en');
		expect(cut.length).toBeLessThanOrEqual(MAX_SENTENCE);
		expect(cut).toContain('needle');
		expect(cut.startsWith('word')).toBe(true);
		expect(cut.endsWith('more')).toBe(true);
	});

	it('survives a language that is not one', () => {
		expect(sentenceAround('', 'x', ' y.', 'not a tag!')).toBe('x y.');
	});
});
