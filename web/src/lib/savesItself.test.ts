import { describe, expect, it } from 'vitest';
import { savesItself } from './savesItself';

function field(value: string) {
	const target = new EventTarget() as HTMLTextAreaElement;
	target.value = value;
	const saved: string[] = [];
	const gone = savesItself(value, (text) => void saved.push(text))(target);
	return { target, saved, gone, leave: () => target.dispatchEvent(new Event('change')) };
}

describe('a field that is saved without a button', () => {
	it('is saved when it is left, and once', async () => {
		const { target, saved, gone, leave } = field('');
		target.value = 'typed';
		leave();
		gone();
		await Promise.resolve();
		expect(saved).toEqual(['typed']);
	});

	it('is saved when it goes away with something typed in it', async () => {
		const { target, saved, gone } = field('before');
		target.value = 'before and more';
		gone();
		await Promise.resolve();
		expect(saved).toEqual(['before and more']);
	});

	it('saves nothing when nothing was typed', async () => {
		const { saved, gone, leave } = field('before');
		leave();
		gone();
		await Promise.resolve();
		expect(saved).toEqual([]);
	});
});
