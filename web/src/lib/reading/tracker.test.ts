import { describe, expect, it } from 'vitest';
import table from './tracker.table.json';
import { ReadingTracker, type ReadingChunk } from './tracker';

interface Event {
	t: number;
	do: string;
	id?: string;
	words?: number | null;
	turned?: boolean;
	pages?: number;
	window?: number[];
	on?: boolean;
}

/** The table is the app's too (`ReadingTrackerTest.kt`). Times are seconds from a fixed start. */
const START = 1_700_000_000;

describe('ReadingTracker', () => {
	it.each(table)('$name', ({ events, chunks, samples }) => {
		const paces: number[] = [];
		const tracker = new ReadingTracker({
			newClientId: () => 'id',
			onSample: (s) => paces.push(s)
		});
		const sent: unknown[] = [];
		for (const e of events as Event[]) {
			const now = (START + e.t) * 1000;
			let chunk: ReadingChunk | null = null;
			if (e.do === 'shown') {
				const window = e.window as [number, number] | undefined;
				const page = { id: e.id!, words: e.words ?? null, pages: e.pages, window };
				chunk = tracker.shown(now, page, e.turned!);
			} else if (e.do === 'leave') chunk = tracker.leave(now);
			else if (e.do === 'hide') chunk = tracker.hide(now);
			else if (e.do === 'unhide') tracker.unhide(now);
			else if (e.do === 'speak') chunk = tracker.speaking(now, e.on!);
			else chunk = tracker.tick(now);
			if (chunk) {
				const { started_at, seconds, words } = chunk;
				sent.push({ at: e.t, started_at: started_at - START, seconds, words });
			}
		}
		expect(sent).toEqual(chunks);
		expect(paces).toEqual(samples);
	});
});
