import { describe, expect, it } from 'vitest';
import { ApiError } from './api/client';
import {
	basename,
	errorMessage,
	formatBytes,
	formatClock,
	formatDuration,
	groupCredits,
	hueFromText,
	identifiedText,
	linkSummary,
	loginErrorMessage,
	seriesLabel,
	sortTracks,
	summaryCounts,
	waitText
} from './format';

describe('formatDuration (h:mm)', () => {
	it('formats hours and minutes', () => {
		expect(formatDuration(3725)).toBe('1:02');
		expect(formatDuration(36000)).toBe('10:00');
		expect(formatDuration(59)).toBe('0:01');
		expect(formatDuration(0)).toBe('0:00');
	});
	it('rounds to the nearest minute', () => {
		expect(formatDuration(89)).toBe('0:01');
		expect(formatDuration(3570)).toBe('1:00');
	});
	it('gives an empty text for missing or bad values', () => {
		expect(formatDuration(null)).toBe('');
		expect(formatDuration(undefined)).toBe('');
		expect(formatDuration(-1)).toBe('');
		expect(formatDuration(Number.NaN)).toBe('');
	});
});

describe('formatClock', () => {
	it('uses m:ss under an hour and h:mm:ss above', () => {
		expect(formatClock(75)).toBe('1:15');
		expect(formatClock(5)).toBe('0:05');
		expect(formatClock(3725.9)).toBe('1:02:05');
		expect(formatClock(null)).toBe('');
	});
});

describe('formatBytes', () => {
	it('uses binary units', () => {
		expect(formatBytes(512)).toBe('512 B');
		expect(formatBytes(1536)).toBe('1.5 KB');
		expect(formatBytes(5 * 1024 * 1024)).toBe('5.0 MB');
		expect(formatBytes(250 * 1024 * 1024)).toBe('250 MB');
	});
});

describe('track and credit helpers', () => {
	it('sorts tracks by number, then by path with natural order', () => {
		const files = [
			{ track_no: null, path: 'b/10.mp3' },
			{ track_no: 2, path: 'x/02.mp3' },
			{ track_no: null, path: 'b/9.mp3' },
			{ track_no: 1, path: 'x/01.mp3' }
		];
		expect(sortTracks(files).map((f) => f.path)).toEqual([
			'x/01.mp3',
			'x/02.mp3',
			'b/9.mp3',
			'b/10.mp3'
		]);
	});

	it('groups credits by role', () => {
		const groups = groupCredits([
			{ id: 1, name: 'A', role: 'author' },
			{ id: 2, name: 'N', role: 'narrator' },
			{ id: 3, name: 'B', role: 'author' }
		]);
		expect(groups.authors.map((c) => c.name)).toEqual(['A', 'B']);
		expect(groups.narrators.map((c) => c.name)).toEqual(['N']);
		expect(groups.translators).toEqual([]);
	});

	it('shows the series index only when known', () => {
		expect(seriesLabel({ name: 'Dune', index: 2 })).toBe('Dune #2');
		expect(seriesLabel({ name: 'Dune', index: 2.5 })).toBe('Dune #2.5');
		expect(seriesLabel({ name: 'Dune', index: null })).toBe('Dune');
	});

	it('takes the last path part', () => {
		expect(basename('Dune/01.mp3')).toBe('01.mp3');
		expect(basename('a.epub')).toBe('a.epub');
	});

	it('gives the same hue for the same text, within 0-359', () => {
		expect(hueFromText('Dune')).toBe(hueFromText('Dune'));
		expect(hueFromText('Dune')).toBeGreaterThanOrEqual(0);
		expect(hueFromText('Dune')).toBeLessThan(360);
	});
});

describe('messages', () => {
	it('words a wait time', () => {
		expect(waitText(1)).toBe('1 second');
		expect(waitText(30)).toBe('30 seconds');
		expect(waitText(120)).toBe('2 minutes');
		expect(waitText(7200)).toBe('2 hours');
	});

	it('tells the retry time for 429 and 503', () => {
		expect(errorMessage(new ApiError(429, 'too_many_attempts', 'x', 90))).toContain('2 minutes');
		expect(errorMessage(new ApiError(503, 'server_busy', 'x', 3))).toContain('3 seconds');
		expect(errorMessage(new ApiError(429, 'too_many_attempts', 'x'))).toMatch(/Wait a little/);
	});

	it('reports an unreachable server', () => {
		expect(errorMessage(new ApiError(0, 'network', 'x'))).toMatch(/Cannot reach the server/);
	});

	it('words a failed login', () => {
		expect(loginErrorMessage(new ApiError(401, 'invalid_credentials', 'raw'))).toBe(
			'Wrong username or password.'
		);
		expect(loginErrorMessage(new ApiError(429, 'too_many_attempts', 'raw', 10))).toContain(
			'10 seconds'
		);
	});

	it('says what merging the duplicates did', () => {
		expect(linkSummary({ merged_works: 0, kept_apart: 0 })).toBe('Nothing to merge.');
		expect(linkSummary({ merged_works: 1, kept_apart: 0 })).toBe('Merged 1 duplicate.');
		expect(linkSummary({ merged_works: 3, kept_apart: 2 })).toBe(
			'Merged 3 duplicates. 2 groups of look-alikes left for you to check.'
		);
	});

	it('lists the numeric parts of a scan summary', () => {
		expect(summaryCounts({ added: 3, books_seen: 5, note: 'x' })).toEqual([
			['added', 3],
			['books seen', 5]
		]);
		expect(summaryCounts('done')).toEqual([]);
		expect(summaryCounts(null)).toEqual([]);
	});
});

describe('who identified a book', () => {
	it('names the user and the day, or says the account is gone', () => {
		const day = new Date(1_800_000_000 * 1000).toLocaleDateString(undefined, {
			dateStyle: 'medium'
		});
		expect(identifiedText('ana', 1_800_000_000)).toBe(`Identified by ana · ${day}`);
		expect(identifiedText(null, 1_800_000_000)).toBe(`Identified by a deleted user · ${day}`);
	});
});
