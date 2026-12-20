// Pure helpers for the hand-written SVG charts: scales, ticks and layout. No DOM.

/** Round a maximum up to a "nice" number (1, 2, 5 times a power of ten); at least 1. */
export function niceMax(max: number): number {
	if (!Number.isFinite(max) || max <= 1) return 1;
	const power = 10 ** Math.floor(Math.log10(max));
	for (const step of [1, 2, 5, 10]) {
		if (max <= step * power) return step * power;
	}
	return 10 * power;
}

/**
 * Whole-number tick values from 0 up to a nice maximum, with at most `target + 1` ticks
 * (counts are whole numbers: no 0.5 books). The last tick is the top of the scale.
 */
export function niceTicks(max: number, target = 4): number[] {
	const top = Math.max(1, Math.ceil(max));
	const rough = top / target;
	const power = 10 ** Math.floor(Math.log10(rough));
	let step = 10 * power;
	for (const m of [1, 2, 5, 10]) {
		if (rough <= m * power) {
			step = m * power;
			break;
		}
	}
	step = Math.max(1, Math.round(step));
	const last = Math.ceil(top / step) * step;
	const ticks: number[] = [];
	for (let v = 0; v <= last; v += step) ticks.push(v);
	return ticks;
}

/** A linear scale from `[0, domainMax]` to `[0, rangeSize]` (zero maps to zero). */
export function linearScale(domainMax: number, rangeSize: number): (value: number) => number {
	if (!(domainMax > 0)) return () => 0;
	return (value) => (Math.max(0, value) / domainMax) * rangeSize;
}

export interface ChartSeries {
	key: string;
	label: string;
	/** A CSS colour, normally a variable: `var(--chart-ebook)`. */
	color: string;
	values: number[];
}

export interface Band {
	/** Left edge of the whole slot of category `i`. */
	start: number;
	/** Left edge of the bar in it. */
	x: number;
	barWidth: number;
	/** Centre of the slot. */
	center: number;
}

/**
 * Evenly spaced slots for `count` categories across `width`, with a bar in each that fills
 * `fill` of the slot and is at most `maxBar` wide.
 */
export function bands(count: number, width: number, fill = 0.7, maxBar = 44): Band[] {
	if (count < 1 || !(width > 0)) return [];
	const slot = width / count;
	const barWidth = Math.min(slot * fill, maxBar);
	return Array.from({ length: count }, (_, i) => {
		const start = i * slot;
		return { start, x: start + (slot - barWidth) / 2, barWidth, center: start + slot / 2 };
	});
}

export interface Segment {
	/** Index of the series. */
	series: number;
	value: number;
	/** Top edge, measured down from the top of the plot. */
	y: number;
	height: number;
}

/**
 * Stack `values` (one per series, bottom first) into segments inside a plot `plotHeight` tall
 * whose top is `domainMax`. Zero values give no segment.
 */
export function stack(values: number[], domainMax: number, plotHeight: number): Segment[] {
	const scale = linearScale(domainMax, plotHeight);
	const segments: Segment[] = [];
	let running = 0;
	values.forEach((value, series) => {
		if (!(value > 0)) return;
		const bottom = plotHeight - scale(running);
		running += value;
		const top = plotHeight - scale(running);
		segments.push({ series, value, y: top, height: bottom - top });
	});
	return segments;
}

/**
 * Which labels to show on an axis with `count` slots of `slot` pixels each, when a label needs
 * `labelWidth` pixels: every n-th one, always starting with the first.
 */
export function labelEvery(slot: number, labelWidth: number): number {
	if (!(slot > 0)) return 1;
	return Math.max(1, Math.ceil(labelWidth / slot));
}

/** Largest stacked total of the columns (each column is a list of series values). */
export function maxTotal(columns: number[][]): number {
	return columns.reduce(
		(max, col) =>
			Math.max(
				max,
				col.reduce((a, b) => a + b, 0)
			),
		0
	);
}
