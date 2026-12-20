import { describe, expect, it } from 'vitest';
import { ListeningTracker } from './listening';

function tracker(chunkSeconds = 60) {
	let n = 0;
	return new ListeningTracker({ chunkSeconds, newClientId: () => `id-${(n += 1)}` });
}

/** Tick every `step` ms from `from` to `to` (ms) and collect the chunks. */
function run(t: ListeningTracker, from: number, to: number, step = 250) {
	const chunks = [];
	for (let ms = from; ms <= to; ms += step) {
		const c = t.tick(ms);
		if (c) chunks.push(c);
	}
	return chunks;
}

describe('ListeningTracker', () => {
	it('cuts a chunk every chunkSeconds of playing', () => {
		const t = tracker(60);
		const chunks = run(t, 1_000_000, 1_000_000 + 130_000);
		expect(chunks.map((c) => c.seconds)).toEqual([60, 60]);
		expect(chunks[0].started_at).toBe(1000);
		expect(chunks[1].started_at).toBe(1060);
		expect(chunks.map((c) => c.client_id)).toEqual(['id-1', 'id-2']);
	});

	it('flush returns what is owed when playback stops', () => {
		const t = tracker(60);
		run(t, 5_000, 5_000 + 20_000);
		const chunk = t.flush(5_000 + 20_000);
		expect(chunk).toMatchObject({ seconds: 20, started_at: 5 });
		expect(t.flush(5_000 + 21_000)).toBeNull();
	});

	it('does not count less than a second', () => {
		const t = tracker();
		t.tick(1000);
		expect(t.flush(1400)).toBeNull();
	});

	it('does not count a frozen tab as listening', () => {
		const t = tracker();
		t.tick(0);
		t.tick(1_000); // 1 s
		t.tick(3_600_000); // the laptop slept for an hour: counts at most maxTickSeconds
		const chunk = t.flush(3_600_000);
		expect(chunk?.seconds).toBe(6);
	});

	it('does not count the time between a pause and the next play', () => {
		const t = tracker();
		run(t, 0, 10_000);
		const first = t.flush(10_000);
		expect(first?.seconds).toBe(10);
		run(t, 500_000, 505_000);
		const second = t.flush(505_000);
		expect(second).toMatchObject({ seconds: 5, started_at: 500 });
	});

	it('never makes a chunk longer than an hour', () => {
		const t = tracker(7200);
		const chunks = run(t, 0, 7_300_000, 1000);
		expect(chunks.every((c) => c.seconds <= 3600 && c.seconds >= 1)).toBe(true);
	});
});
