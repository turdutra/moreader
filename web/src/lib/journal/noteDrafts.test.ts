import { describe, expect, it } from 'vitest';
import { noteDraft, setNoteDraft } from './noteDrafts';

describe('note drafts', () => {
	it('are kept per user and dropped when done', () => {
		setNoteDraft(1, 'a', { text: 'half', base: '' });
		expect(noteDraft(1, 'a')).toEqual({ text: 'half', base: '' });
		expect(noteDraft(2, 'a')).toBeNull();
		setNoteDraft(1, 'a', null);
		expect(noteDraft(1, 'a')).toBeNull();
	});
});
