import { describe, expect, it } from 'vitest';
import { actionForKey, actionForTap } from './pageActions';

describe('keys', () => {
	it('turns pages with the arrows, page keys and space', () => {
		expect(actionForKey('ArrowRight', false)).toBe('next');
		expect(actionForKey('ArrowLeft', false)).toBe('prev');
		expect(actionForKey('PageDown', false)).toBe('next');
		expect(actionForKey('PageUp', false)).toBe('prev');
		expect(actionForKey(' ', false)).toBe('next');
	});
	it('flips the arrows for right-to-left books', () => {
		expect(actionForKey('ArrowRight', true)).toBe('prev');
		expect(actionForKey('ArrowLeft', true)).toBe('next');
		expect(actionForKey('PageDown', true)).toBe('next');
	});
	it('ignores other keys', () => {
		expect(actionForKey('a', false)).toBeNull();
		expect(actionForKey('Enter', false)).toBeNull();
	});
});

describe('taps', () => {
	it('uses the outer quarters to turn pages and the middle for the bars', () => {
		expect(actionForTap(10, 400, false)).toBe('prev');
		expect(actionForTap(390, 400, false)).toBe('next');
		expect(actionForTap(200, 400, false)).toBe('toggle-chrome');
		expect(actionForTap(100, 400, false)).toBe('toggle-chrome');
	});
	it('flips the sides for right-to-left books', () => {
		expect(actionForTap(10, 400, true)).toBe('next');
		expect(actionForTap(390, 400, true)).toBe('prev');
	});
	it('shows the bars when the width is unknown', () => {
		expect(actionForTap(10, 0, false)).toBe('toggle-chrome');
	});
});
