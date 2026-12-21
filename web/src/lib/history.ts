// Reading statuses and the years to filter by.

/** The message of each reading status: show it with `t()`. */
export const STATUS_LABELS = {
	want: 'common.wantToRead',
	reading: 'common.reading',
	finished: 'common.finished',
	abandoned: 'common.abandoned'
} as const;

/** The years to offer in a filter: the ones with data, plus `current`, newest first. */
export function yearChoices(available: number[], current: number): number[] {
	return [...new Set([...available, current])].sort((a, b) => b - a);
}
