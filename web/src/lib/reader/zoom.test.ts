import { describe, expect, it } from 'vitest';
import { FIT, MAX_ZOOM, clampView, zoomAt } from './zoom';

const view = { width: 400, height: 600 };
const picture = { width: 400, height: 300 };

describe('zoom', () => {
	it('stays between fitting and the most', () => {
		expect(zoomAt(FIT, 0.1, 0, 0, view, picture)).toEqual(FIT);
		expect(zoomAt(FIT, 1000, 0, 0, view, picture).scale).toBe(MAX_ZOOM);
	});
	it('keeps the point under the finger where it is', () => {
		const v = zoomAt(FIT, 2, 100, 0, view, picture);
		expect(v).toEqual({ scale: 2, x: -100, y: 0 });
	});
	it('cannot drag the picture out of the view', () => {
		expect(clampView({ scale: 2, x: 999, y: -999 }, view, picture)).toEqual({
			scale: 2,
			x: 200,
			y: 0
		});
		expect(clampView({ scale: 1, x: 5, y: 5 }, view, picture)).toEqual(FIT);
	});
});
