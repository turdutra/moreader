import { describe, expect, it } from 'vitest';
import { temporaryPassword } from './temporaryPassword';

describe('temporaryPassword', () => {
	it('is four groups of four readable characters, new each time', () => {
		const a = temporaryPassword();
		expect(a).toMatch(/^([a-hjkmnp-z2-9]{4}-){3}[a-hjkmnp-z2-9]{4}$/);
		expect(temporaryPassword()).not.toBe(a);
	});

	it('draws again instead of favouring some letters', () => {
		let calls = 0;
		const password = temporaryPassword((bytes) => {
			// 248..255 are rejected; the second draw is all zeros.
			bytes.fill(calls++ === 0 ? 255 : 0);
		});
		expect(calls).toBe(2);
		expect(password).toBe('aaaa-aaaa-aaaa-aaaa');
	});
});
