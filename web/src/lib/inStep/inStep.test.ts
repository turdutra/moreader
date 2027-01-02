import { beforeEach, describe, expect, it } from 'vitest';
import shared from '../../../../fixtures/in-step.json';
import { createApi } from '../api/client';
import { getInStep } from '../api/inStep';
import type { ProgressInfo } from '../api/progress';
import type { LoadedItem } from '../bookPage';
import { inStepSection } from './menu';
import { placeAt, secondsOf, worthOffering, type InStepMap } from './map';
import { decline, declined, listeningOffer, readingOffer } from './offer';

interface Row extends InStepMap {
	name: string;
	to_place: [number, number | null, number][];
	to_seconds: [string, number, number | null][];
	offer: [number, number, boolean][];
}

const table = shared as unknown as { maps: Row[] };

describe('the shared table of conversions', () => {
	it.each(table.maps)('$name', (map) => {
		for (const [seconds, chapter, progression] of map.to_place) {
			const found = placeAt(map, seconds);
			if (chapter === null) expect(found, `${seconds}`).toBeNull();
			else {
				expect(found?.href, `${seconds}`).toBe(map.chapters[chapter]);
				expect(found?.progression, `${seconds}`).toBeCloseTo(progression);
			}
		}
		for (const [href, progression, seconds] of map.to_seconds) {
			const found = secondsOf(map, href, progression);
			if (seconds === null) expect(found, `${href} ${progression}`).toBeNull();
			else expect(found, `${href} ${progression}`).toBeCloseTo(seconds);
		}
		for (const [here, there, worth] of map.offer) {
			expect(worthOffering(map, here, there), `${here} to ${there}`).toBe(worth);
		}
	});
});

const map = table.maps[0];

function saved(values: Partial<ProgressInfo>): ProgressInfo {
	return { item_id: 1, locator: {}, percent: 10, updated_at: 100, changed_at: 100, ...values };
}
const ebook = (progression: number, updated_at: number, percent = 10) =>
	saved({
		locator: { href: 'OEBPS/ch 1.xhtml', locations: { progression } },
		updated_at,
		percent
	});
const audio = (position_s: number, updated_at: number, percent = 10) =>
	saved({ position_s, updated_at, percent });

describe('the offers', () => {
	const here = { href: 'OEBPS/ch 1.xhtml', progression: 0.1 };

	it('the reader is offered where listening got to, with the words of the place', () => {
		expect(readingOffer(map, here, ebook(0.1, 100), audio(930, 200))).toEqual({
			seconds: 930,
			title: 'Chapter 2',
			place: { href: 'OEBPS/ch2.xhtml', progression: 0.5 }
		});
		// Never opened: from the start.
		expect(readingOffer(map, null, null, audio(930, 200))?.seconds).toBe(930);
	});

	it('not when it is older, near, finished or outside the map', () => {
		expect(readingOffer(map, here, ebook(0.1, 300), audio(930, 200))).toBeNull();
		expect(readingOffer(map, here, ebook(0.1, 100), audio(100, 200))).toBeNull();
		expect(readingOffer(map, here, ebook(0.1, 100, 100), audio(930, 200))).toBeNull();
		expect(readingOffer(map, here, ebook(0.1, 100), audio(930, 200, 99.5))).toBeNull();
		expect(readingOffer(map, here, ebook(0.1, 100), audio(5, 200))).toBeNull();
		expect(readingOffer(map, here, ebook(0.1, 100), null)).toBeNull();
	});

	it('the player is offered where reading got to', () => {
		expect(listeningOffer(map, 100, ebook(0.5, 200), audio(100, 100))).toEqual({
			seconds: 330,
			title: 'Chapter 1'
		});
		expect(listeningOffer(map, 100, ebook(0.5, 50), audio(100, 100))).toBeNull();
		expect(listeningOffer(map, 300, ebook(0.5, 200), audio(300, 100))).toBeNull();
		expect(listeningOffer(map, 100, null, audio(100, 100))).toBeNull();
	});
});

describe('the menu of the Read button', () => {
	const full = { ...map, level: 1, ebook_item_id: 1, audio_item_id: 2, made_at: 0 };
	const items = (e: ProgressInfo | null, a: ProgressInfo | null) =>
		[
			{ item: { id: 1, kind: 'epub' }, progress: e },
			{ item: { id: 2, kind: 'audio' }, progress: a }
		] as unknown as LoadedItem[];
	const href = (id: number) => `/read/${id}`;

	it('offers the way of whichever format is behind', () => {
		const listened = inStepSection(full, items(ebook(0.1, 100), audio(930, 200)), href);
		expect(listened.section?.items[0].href).toBe('/read/1?instep=1');
		const read = inStepSection(full, items(ebook(0.9, 200), audio(100, 100)), href);
		expect(read.section?.items[0].href).toBeUndefined();
		expect(read.listenAt).toBeCloseTo(570);
		expect(inStepSection(full, items(ebook(0.1, 100), null), href).section).toBeNull();
	});
});

describe('declined', () => {
	beforeEach(() => {
		const store = new Map<string, string>();
		globalThis.localStorage = {
			getItem: (k: string) => store.get(k) ?? null,
			setItem: (k: string, v: string) => void store.set(k, v)
		} as Storage;
	});

	it('is remembered until the other place moves', () => {
		const offer = { seconds: 930, title: '' };
		expect(declined(1, offer)).toBe(false);
		decline(1, offer);
		expect(declined(1, offer)).toBe(true);
		expect(declined(1, { seconds: 960, title: '' })).toBe(true);
		expect(declined(1, { seconds: 1200, title: '' })).toBe(false);
		expect(declined(2, offer)).toBe(false);
	});
});

describe('asking the server', () => {
	const answers = (status: number, body: string | null) =>
		createApi({ baseUrl: 'http://server.test', fetch: async () => new Response(body, { status }) });

	it('a book without a map has an empty answer, not an error', async () => {
		expect(await getInStep(7, 1, answers(204, null))).toBeNull();
	});

	it('a failure is a failure', async () => {
		await expect(getInStep(7, 1, answers(500, '{}'))).rejects.toMatchObject({ status: 500 });
	});
});
