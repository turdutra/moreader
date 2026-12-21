// Pure helpers for star ratings. A rating is stored in half stars: 1 (half a star) to 10 (five
// stars); 0 means "no rating" in the widget (the API uses null).

import { t } from './i18n/index.svelte';

export const MAX_HALF_STARS = 10;

/** `7` -> `3.5`, `10` -> `5`, `1` -> `0.5`. */
export function starsText(halfStars: number): string {
	return String(halfStars / 2);
}

/** A sentence for screen readers and tooltips: `Rated 3.5 out of 5`. */
export function ratingLabel(halfStars: number | null | undefined): string {
	if (!halfStars) return t('common.notRated');
	const n = halfStars / 2;
	return t(n === 1 ? 'web.rating.one' : 'web.rating.out', { stars: starsText(halfStars) });
}

/** Keep a value inside 0 to 10 and make it a whole number of half stars. */
export function clampHalfStars(value: number): number {
	if (!Number.isFinite(value)) return 0;
	return Math.min(MAX_HALF_STARS, Math.max(0, Math.round(value)));
}

/**
 * The rating a keyboard key leads to, or `null` if the key does nothing. Arrows step by half a
 * star, Home and End go to the ends, Delete and Backspace clear.
 */
export function ratingAfterKey(current: number, key: string): number | null {
	switch (key) {
		case 'ArrowRight':
		case 'ArrowUp':
			return clampHalfStars(current + 1);
		case 'ArrowLeft':
		case 'ArrowDown':
			return clampHalfStars(current - 1);
		case 'Home':
			return 0;
		case 'End':
			return MAX_HALF_STARS;
		case 'Delete':
		case 'Backspace':
			return 0;
		default:
			return null;
	}
}

/**
 * The rating under a pointer: `x` pixels from the left of a row of five stars that is `width`
 * pixels wide. The left half of a star is a half star. Outside the row it clamps.
 */
export function ratingFromPointer(x: number, width: number): number {
	if (!(width > 0)) return 0;
	return clampHalfStars(Math.ceil((x / width) * MAX_HALF_STARS));
}

/** Points of a five-pointed star centred on `(cx, cy)`, as an SVG `points` value. */
export function starPoints(cx: number, cy: number, outer: number, inner: number): string {
	const points: string[] = [];
	for (let i = 0; i < 10; i += 1) {
		const radius = i % 2 === 0 ? outer : inner;
		const angle = -Math.PI / 2 + (i * Math.PI) / 5;
		const x = cx + radius * Math.cos(angle);
		const y = cy + radius * Math.sin(angle);
		points.push(`${x.toFixed(2)},${y.toFixed(2)}`);
	}
	return points.join(' ');
}
