// The app's cases (PlaybackRulesTest.kt).
import { describe, expect, it } from 'vitest';
import { backFrom, isJump, restartEnd, rewindSeconds, rewindTarget } from './playbackRules';
import { buildTimeline } from './timeline';

describe('going back after a pause', () => {
	it('goes further the longer the pause', () => {
		for (const [pause, back] of [
			[0, 0],
			[9_999, 0],
			[10_000, 3],
			[59_999, 3],
			[60_000, 10],
			[299_999, 10],
			[300_000, 20],
			[1_799_999, 20],
			[1_800_000, 30],
			[86_400_000, 30]
		]) {
			expect(rewindSeconds(pause), `${pause} ms`).toBe(back);
		}
	});

	it('never goes before the chapter, not from another place, and less what was taken already', () => {
		expect(rewindTarget(500, 500, 0, 600_000, 0)).toBe(480);
		expect(rewindTarget(500, 500, 0, 600_000, 490)).toBe(490);
		expect(rewindTarget(500, 500, 0, 600_000, 500)).toBeNull();
		expect(rewindTarget(560, 500, 0, 600_000, 0)).toBeNull();
		// The sleep timer took 15 of the 30 already.
		expect(rewindTarget(500, 500, 15, 8 * 3_600_000, 0)).toBe(485);
		expect(rewindTarget(500, 500, 15, 30_000, 0)).toBeNull();
	});
});

describe('jumps', () => {
	it('counts long moves, and short ones only to a chosen place', () => {
		expect(isJump(100, 130, false)).toBe(false);
		expect(isJump(100, 161, false)).toBe(true);
		expect(isJump(100, 95, true)).toBe(true);
		expect(isJump(100, 100.4, true)).toBe(false);
	});
});

describe('the sleep timer', () => {
	it('goes back by the fade, within the chapter', () => {
		expect(backFrom(100, 1, 0)).toBe(85);
		expect(backFrom(100, 2, 0)).toBe(70);
		expect(backFrom(100, 2, 90)).toBe(90);
	});

	it('restarted at a chapter end waits for the next one', () => {
		const timeline = buildTimeline([{ id: 1, duration_s: 900 }]);
		const chapters = [
			{ title: 'One', start_s: 0 },
			{ title: 'Two', start_s: 300 },
			{ title: 'Three', start_s: 600 }
		];
		expect(restartEnd(timeline, chapters, 100, 1)).toBe(300);
		expect(restartEnd(timeline, chapters, 284, 1)).toBe(600);
	});
});
