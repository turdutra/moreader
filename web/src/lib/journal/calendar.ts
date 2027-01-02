// The calendar of the days read and listened (ADR 0039, slice 3). Pure.

export interface Month {
	/** 1 to 12. */
	month: number;
	/** Empty cells before the first day; weeks start on Sunday. */
	blank: number;
	/** `YYYY-MM-DD`, in order. */
	days: string[];
}

export function months(year: number): Month[] {
	return Array.from({ length: 12 }, (_, i) => {
		const count = new Date(Date.UTC(year, i + 1, 0)).getUTCDate();
		const prefix = `${year}-${String(i + 1).padStart(2, '0')}-`;
		return {
			month: i + 1,
			blank: new Date(Date.UTC(year, i, 1)).getUTCDay(),
			days: Array.from({ length: count }, (_, d) => prefix + String(d + 1).padStart(2, '0'))
		};
	});
}

/** The step of the colour scale: 0 nothing, then under 15 min, 1 h, 2 h, and more. */
export function level(seconds: number): 0 | 1 | 2 | 3 | 4 {
	if (seconds <= 0) return 0;
	if (seconds < 15 * 60) return 1;
	if (seconds < 60 * 60) return 2;
	return seconds < 2 * 60 * 60 ? 3 : 4;
}

/** "Your year" is there for past years, and for the current one from December on. */
export function hasYearCard(year: number, today: Date): boolean {
	const current = today.getFullYear();
	return year < current || (year === current && today.getMonth() === 11);
}

/** The month (1 to 12) with the most finished books, null without any. The first of equals. */
export function busiestMonth(counts: number[]): number | null {
	const most = Math.max(0, ...counts);
	return most > 0 ? counts.indexOf(most) + 1 : null;
}
