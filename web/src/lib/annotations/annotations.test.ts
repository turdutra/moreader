import { describe, expect, it } from 'vitest';
import { createApi } from '../api/client';
import type { Annotation } from '../api/reader2';
import {
	annotationLocator,
	audioBookmarkLocator,
	audioPositionOf,
	colorToken,
	placeLabel,
	sortAnnotations,
	textOf,
	withAnnotation,
	withoutAnnotation
} from './list';
import { AnnotationStore } from './store.svelte';

const note = (id: string, locator: unknown, more: Partial<Annotation> = {}): Annotation => ({
	id,
	item_id: 1,
	kind: 'highlight',
	locator,
	created_at: 100,
	updated_at: 100,
	...more
});

const ebook = (id: string, total: number, progression = 0, created = 100) =>
	note(
		id,
		{ href: 'c.xhtml', locations: { totalProgression: total, progression } },
		{ created_at: created }
	);

describe('order of the annotation list', () => {
	it('follows the place in the book, not the time of writing', () => {
		const list = [ebook('late', 0.9, 0, 1), ebook('early', 0.1, 0, 3), ebook('middle', 0.5, 0, 2)];
		expect(sortAnnotations(list).map((a) => a.id)).toEqual(['early', 'middle', 'late']);
	});

	it('breaks ties by chapter place, then age; unknown places go last', () => {
		const list = [
			note('nowhere', {}),
			ebook('b', 0.5, 0.2),
			ebook('newer', 0.5, 0.1, 200),
			ebook('a', 0.5, 0.1, 100)
		];
		expect(sortAnnotations(list).map((a) => a.id)).toEqual(['a', 'newer', 'b', 'nowhere']);
	});

	it('orders audio bookmarks by time and comic ones by page', () => {
		const audio = [
			note('2', { type: 'audio', position_s: 120 }),
			note('1', { type: 'audio', position_s: 7 })
		];
		expect(sortAnnotations(audio).map((a) => a.id)).toEqual(['1', '2']);
		const comic = [note('p9', { type: 'comic', page: 9 }), note('p2', { type: 'comic', page: 2 })];
		expect(sortAnnotations(comic).map((a) => a.id)).toEqual(['p2', 'p9']);
	});

	it('replaces and removes by id', () => {
		let list = withAnnotation([ebook('a', 0.2)], ebook('b', 0.1));
		list = withAnnotation(list, ebook('a', 0.05));
		expect(list.map((a) => a.id)).toEqual(['a', 'b']);
		expect(withoutAnnotation(list, 'a').map((a) => a.id)).toEqual(['b']);
	});
});

describe('labels and locators', () => {
	it('names the place', () => {
		expect(placeLabel(note('a', { type: 'audio', position_s: 3723 }))).toBe('1:02:03');
		expect(placeLabel(note('a', { type: 'comic', page: 4 }))).toBe('Page 4');
		expect(
			placeLabel(note('a', { href: 'pdf', type: 'application/pdf', locations: { position: 3 } }))
		).toBe('Page 3');
		expect(
			placeLabel(
				note('a', { href: 'c', title: 'Chapter 2', locations: { totalProgression: 0.41 } })
			)
		).toBe('Chapter 2 · 41%');
		expect(placeLabel(note('a', null))).toBe('Unknown place');
	});

	it('writes a Readium Locator with its text', () => {
		const locator = annotationLocator(
			{
				href: 'c.xhtml',
				type: 'application/xhtml+xml',
				title: 'One',
				progression: 0.25,
				totalProgression: 1.5,
				cfi: 'epubcfi(/6/4)'
			},
			{ before: 'he ', highlight: 'kicked', after: ' the' }
		);
		expect(locator).toEqual({
			href: 'c.xhtml',
			type: 'application/xhtml+xml',
			title: 'One',
			locations: { progression: 0.25, totalProgression: 1, cfi: 'epubcfi(/6/4)' },
			text: { before: 'he ', highlight: 'kicked', after: ' the' }
		});
		expect(textOf(note('a', locator)).highlight).toBe('kicked');
		expect(textOf(note('a', { text: { highlight: 7 } }))).toEqual({});
	});

	it('writes an audio bookmark and reads it back', () => {
		expect(audioBookmarkLocator(12.345, 9)).toEqual({
			type: 'audio',
			position_s: 12.3,
			file_id: 9
		});
		expect(audioBookmarkLocator(-1, null)).toEqual({ type: 'audio', position_s: 0 });
		expect(audioPositionOf(note('a', audioBookmarkLocator(8)))).toBe(8);
		expect(audioPositionOf(note('a', { position_s: 8 }))).toBeNull();
	});

	it('falls back to yellow for a colour it does not know', () => {
		expect(colorToken('purple')).toBe('--highlight-purple');
		expect(colorToken('octarine')).toBe('--highlight-yellow');
		expect(colorToken(null)).toBe('--highlight-yellow');
	});
});

describe('the store of one item', () => {
	function server() {
		let fail = false;
		const client = createApi({
			baseUrl: 'http://test',
			fetch: (async (request: Request) => {
				const json = (body: unknown, status = 200) =>
					new Response(status === 204 ? null : JSON.stringify(body), {
						status,
						headers: { 'Content-Type': 'application/json' }
					});
				if (fail) return json({ error: 'nope', message: 'Not now.' }, 500);
				if (request.method === 'GET') return json([ebook('b', 0.6), ebook('a', 0.3)]);
				if (request.method === 'POST') return json(ebook('c', 0.1), 201);
				if (request.method === 'PATCH') return json({ ...ebook('a', 0.3), note: 'hm' });
				return json(null, 204);
			}) as typeof fetch
		});
		return { client, breakIt: () => (fail = true) };
	}

	it('keeps the list in order through changes, and keeps it on failure', async () => {
		const { client, breakIt } = server();
		const store = new AnnotationStore(1, client);
		await store.load();
		expect(store.list.map((a) => a.id)).toEqual(['a', 'b']);
		await store.add({ kind: 'highlight', locator: {} });
		expect(store.list.map((a) => a.id)).toEqual(['c', 'a', 'b']);
		await store.update('a', { note: 'hm' });
		expect(store.list[1].note).toBe('hm');
		expect(await store.remove('c')).toBe(true);
		breakIt();
		expect(await store.remove('a')).toBe(false);
		expect(store.error).toBe('Not now.');
		expect(store.list.map((a) => a.id)).toEqual(['a', 'b']);
	});
});
