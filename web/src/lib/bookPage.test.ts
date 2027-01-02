// The state behind the book page's buttons and menus (bookPage.ts), and how the menu and the
// review dialog draw it (rendered on the server side).
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { ProgressInfo } from './api/progress';
import type { ReadInfo, ReviewInfo } from './api/reviews';
import type { FileInfo, ItemInfo } from './api/works';
import {
	currentStatus,
	deleteChoices,
	downloadSections,
	formatSections,
	mainFormats,
	formatsOf,
	gearSections,
	isLongReview,
	primaryFormat,
	primaryLabel,
	progressText,
	reviewWrite,
	starPick,
	statusChange,
	statusLabel,
	statusSections,
	type GearState,
	type LoadedItem
} from './bookPage';
import Menu from './components/Menu.svelte';
import ReviewDialog from './components/ReviewDialog.svelte';
import { withNeedsReview } from './organise/filter';

const progress = (percent: number, updated_at = 1, position_s?: number): ProgressInfo =>
	({ percent, updated_at, position_s }) as ProgressInfo;

const loaded = (
	id: number,
	kind: string,
	extra: {
		progress?: ProgressInfo;
		missing?: boolean;
		deletable?: boolean;
		files?: FileInfo[];
	} = {}
): LoadedItem => ({
	item: {
		id,
		kind,
		missing: extra.missing ?? false,
		deletable: extra.deletable ?? false
	} as ItemInfo,
	files: extra.files ?? [],
	error: null,
	progress: extra.progress ?? null
});

const file = (id: number, path: string, size: number, missing = false): FileInfo =>
	({ id, path, size, missing }) as FileInfo;

const idle = { itemId: null, ready: false, playing: false };

const primaryOf = (items: LoadedItem[], player = idle) => {
	const primary = primaryFormat(formatsOf(items))!;
	return { id: primary.item.id, label: primaryLabel(primary, player) };
};

describe('the Read button', () => {
	it('opens the only format', () => {
		expect(primaryOf([loaded(1, 'pdf')])).toEqual({ id: 1, label: 'Read' });
		expect(primaryOf([loaded(1, 'audio')])).toEqual({ id: 1, label: 'Listen' });
	});

	it('opens the format used last, not the preferred one', () => {
		const items = [
			loaded(1, 'epub', { progress: progress(10, 100) }),
			loaded(2, 'audio', { progress: progress(30, 200, 3725) })
		];
		expect(primaryOf(items)).toEqual({ id: 2, label: 'Continue at 1:02:05' });
		items[0].progress = progress(42.4, 300);
		expect(primaryOf(items)).toEqual({ id: 1, label: 'Continue at 42%' });
	});

	it('without any progress prefers the EPUB', () => {
		const items = [loaded(1, 'audio'), loaded(2, 'pdf'), loaded(3, 'epub')];
		expect(primaryOf(items)).toEqual({ id: 3, label: 'Read' });
		expect(formatsOf(items).map((f) => f.label)).toEqual(['EPUB', 'PDF', 'Audiobook']);
	});

	it('says Read again for a finished book and never picks a missing file', () => {
		expect(primaryOf([loaded(1, 'epub', { progress: progress(99.5) })]).label).toBe('Read');
		const items = [
			loaded(1, 'epub', { missing: true, progress: progress(50, 9) }),
			loaded(2, 'pdf')
		];
		expect(primaryOf(items)).toEqual({ id: 2, label: 'Read' });
		expect(primaryFormat(formatsOf([items[0]]))).toBeNull();
	});

	it('pauses and resumes the audiobook that is loaded', () => {
		const items = [loaded(5, 'audio', { progress: progress(20, 1, 60) })];
		expect(primaryOf(items, { itemId: 5, ready: true, playing: true }).label).toBe('Pause');
		expect(primaryOf(items, { itemId: 5, ready: true, playing: false }).label).toBe('Resume');
		expect(primaryOf(items, { itemId: 6, ready: true, playing: true }).label).toBe(
			'Continue at 1:00'
		);
	});

	it('has one to read and one to listen when the book has both', () => {
		const labels = (items: LoadedItem[], player = idle) => {
			const buttons = mainFormats(formatsOf(items));
			return buttons.map((f) => [f.item.id, primaryLabel(f, player, buttons.length > 1)]);
		};
		const items = [
			loaded(1, 'audio', { progress: progress(30, 200, 3725) }),
			loaded(2, 'pdf'),
			loaded(3, 'epub', { progress: progress(42.4, 100) })
		];
		expect(labels(items)).toEqual([
			[3, 'Read · 42%'],
			[1, 'Listen · 1:02:05']
		]);
		expect(labels(items, { itemId: 1, ready: true, playing: true })[1]).toEqual([1, 'Pause']);
		expect(labels([loaded(1, 'audio'), loaded(2, 'epub')])).toEqual([
			[2, 'Read'],
			[1, 'Listen']
		]);
		expect(labels([items[0]])).toEqual([[1, 'Continue at 1:02:05']]);
		// An audiobook whose files are gone has no button.
		expect(labels([loaded(1, 'audio', { missing: true }), loaded(2, 'epub')])).toEqual([
			[2, 'Read']
		]);
		expect(labels([])).toEqual([]);
	});

	it('lists every format with its progress; only readable ones are links', () => {
		const items = [
			loaded(1, 'epub', { progress: progress(42) }),
			loaded(2, 'epub', { missing: true }),
			loaded(3, 'audio', { progress: progress(13, 1, 3725) })
		];
		const [section] = formatSections(formatsOf(items), (id) => `/read/${id}`);
		expect(section.items.map((i) => [i.label, i.detail, i.href])).toEqual([
			['EPUB 1', '42%', '/read/1'],
			['EPUB 2', 'missing', undefined],
			['Audiobook', '1:02:05 · 13%', undefined]
		]);
		expect(progressText(formatsOf([loaded(9, 'pdf')])[0])).toBe('not started');
		expect(progressText(formatsOf([loaded(9, 'pdf', { progress: progress(100) })])[0])).toBe(
			'finished'
		);
	});

	it('offers "Just look" for the primary format, alone when there is one format', () => {
		const one = formatsOf([loaded(1, 'epub')]);
		expect(formatSections(one, (id) => `/read/${id}`, one[0])).toEqual([
			{
				id: 'look',
				items: [{ id: 'look:1', label: 'Just look', disabled: false, href: '/read/1?look=1' }]
			}
		]);
		const two = formatsOf([loaded(1, 'epub'), loaded(3, 'audio')]);
		const audio = two.find((f) => f.audio)!;
		const sections = formatSections(two, (id) => `/read/${id}`, audio);
		expect(sections.map((s) => s.id)).toEqual(['formats', 'look']);
		// The player opens an audiobook itself.
		expect(sections[1].items[0].href).toBeUndefined();
	});
});

describe('the Download menu', () => {
	const items = [
		loaded(1, 'epub', { files: [file(10, 'a/Book.epub', 2048)] }),
		loaded(2, 'audio', { files: [file(11, 'a/01.mp3', 5), file(12, 'a/02.mp3', 5, true)] })
	];

	it('has one entry per file on disk, with its size', () => {
		const sections = downloadSections(items, { fileHref: (id) => `/f/${id}`, send: false });
		expect(sections).toHaveLength(1);
		expect(sections[0].items.map((i) => [i.label, i.detail, i.href])).toEqual([
			['Book.epub', '2.0 KB', '/f/10'],
			['01.mp3', '5 B', '/f/11']
		]);
	});

	it('ends with "Send to e-reader…" only when the server can send', () => {
		const sections = downloadSections(items, { fileHref: String, send: true });
		expect(sections.at(-1)?.items.map((i) => i.label)).toEqual(['Send to e-reader…']);
		expect(downloadSections([], { fileHref: String, send: false })).toEqual([]);
	});
});

const read = (id: number, status: ReadInfo['status'], finished_on?: string): ReadInfo =>
	({ id, status, finished_on }) as ReadInfo;

describe('the Status menu', () => {
	const today = '2026-12-21';

	it('shows the latest status and checks it', () => {
		expect(currentStatus([])).toBeNull();
		expect(statusLabel(null)).toBe('Status');
		expect(statusLabel(currentStatus([read(1, 'reading')]))).toBe('Reading');
		const [choices, history] = statusSections('finished');
		expect(choices.items.map((i) => [i.label, i.checked])).toEqual([
			['Want to read', false],
			['Reading', false],
			['Finished', true],
			['Abandoned', false]
		]);
		expect(history.items.map((i) => i.label)).toEqual(['Reading history…']);
	});

	it('moves an open read on, finishing with today’s date', () => {
		expect(statusChange('finished', [read(3, 'reading')], today)).toEqual({
			kind: 'update',
			id: 3,
			body: { status: 'finished', finished_on: today }
		});
		expect(statusChange('reading', [read(3, 'want')], today)).toEqual({
			kind: 'update',
			id: 3,
			body: { status: 'reading', started_on: today }
		});
		expect(statusChange('reading', [read(3, 'reading')], today)).toBeNull();
	});

	it('starts a new read when none is open', () => {
		expect(statusChange('want', [], today)).toEqual({ kind: 'create', body: { status: 'want' } });
		expect(statusChange('abandoned', [], today)).toEqual({
			kind: 'create',
			body: { status: 'abandoned', finished_on: today }
		});
		// A re-read on another day counts; the same day twice does not.
		expect(statusChange('finished', [read(1, 'finished', '2025-01-01')], today)?.kind).toBe(
			'create'
		);
		expect(statusChange('finished', [read(1, 'finished', today)], today)).toBeNull();
	});
});

const gear = (over: Partial<GearState> = {}) =>
	gearSections({
		admin: false,
		identify: false,
		organise: true,
		annotations: true,
		hidden: false,
		hasReview: false,
		formats: 1,
		deletable: false,
		quarantined: [],
		...over
	});

describe('what can be deleted', () => {
	const epub = loaded(1, 'epub', { deletable: true, files: [file(1, 'a.epub', 10)] });
	const audio = loaded(2, 'audio', {
		deletable: true,
		files: [file(2, 'a/1.mp3', 100), file(3, 'a/2.mp3', 200), file(4, 'a/3.mp3', 400, true)]
	});

	it('is the book when it has one format', () => {
		expect(deleteChoices([epub])).toEqual([
			{
				id: 'all',
				label: 'The whole book',
				itemIds: [1],
				whole: true,
				files: epub.files,
				size: 10,
				error: null
			}
		]);
	});

	it('is the book or one of its formats, without the files that are gone', () => {
		const choices = deleteChoices([audio, epub]);
		expect(choices.map((c) => [c.id, c.label, c.itemIds, c.whole, c.size])).toEqual([
			['all', 'The whole book', [2, 1], true, 310],
			['1', 'EPUB', [1], false, 10],
			['2', 'Audiobook', [2], false, 300]
		]);
	});

	it('is only the format that may be deleted when another may not', () => {
		const pdf = loaded(3, 'pdf', { files: [file(5, 'a.pdf', 1)] });
		expect(deleteChoices([epub, pdf]).map((c) => [c.id, c.whole])).toEqual([['1', false]]);
		expect(deleteChoices([pdf])).toEqual([]);
	});

	it('says when the files could not be listed', () => {
		expect(deleteChoices([{ ...epub, files: [], error: 'no network' }])[0].error).toBe(
			'no network'
		);
	});
});

describe('the gear menu', () => {
	const labels = (sections: ReturnType<typeof gear>) =>
		sections.flatMap((s) => s.items.map((i) => i.label));

	it('has only the personal section for a user, whatever else is true', () => {
		const sections = gear({ formats: 3, quarantined: [{ id: 1, path: 'x.pdf' }] });
		expect(sections.map((s) => s.id)).toEqual(['mine']);
		expect(labels(sections)).toEqual([
			'Hide from my library',
			'Write a review…',
			'Notes and highlights…',
			'File details…'
		]);
	});

	it('offers a user with the permission to identify, in the personal section', () => {
		const sections = gear({ identify: true });
		expect(sections.map((s) => s.id)).toEqual(['mine']);
		expect(labels(sections).at(-1)).toBe('Identify…');
	});

	it('adds the admin section below it for an admin', () => {
		const sections = gear({ admin: true, identify: true, hidden: true, hasReview: true });
		expect(sections.map((s) => [s.id, s.label])).toEqual([
			['mine', undefined],
			['admin', 'Admin']
		]);
		expect(labels(sections)).toEqual([
			'Unhide',
			'Edit review…',
			'Notes and highlights…',
			'File details…',
			'Identify…',
			'Edit details…',
			'Merge into…',
			'Match again'
		]);
	});

	it('offers splitting with two formats and a retry for each set-aside file', () => {
		const sections = gear({
			admin: true,
			formats: 2,
			quarantined: [{ id: 7, path: 'Author/bad.pdf' }]
		});
		expect(labels(sections)).toContain('Split format…');
		expect(sections[1].items.at(-1)).toEqual({
			id: 'retry:7',
			label: 'Retry set-aside file',
			detail: 'bad.pdf'
		});
	});

	it('ends with deleting, for an admin, when a format may be deleted', () => {
		expect(labels(gear({ admin: true, deletable: true })).at(-1)).toBe('Delete…');
		expect(labels(gear({ admin: true }))).not.toContain('Delete…');
		expect(labels(gear({ deletable: true }))).not.toContain('Delete…');
	});

	it('leaves out what an older server does not have', () => {
		expect(labels(gear({ organise: false, annotations: false }))).toEqual([
			'Write a review…',
			'File details…'
		]);
	});

	it('is drawn without the admin section for a user', () => {
		const html = (admin: boolean, identify: boolean) =>
			render(Menu, {
				props: { label: 'Book menu', sections: gear({ admin, identify }), initialOpen: true }
			}).body;
		expect(html(true, true)).toContain('Identify…');
		expect(html(true, true)).toContain('role="separator"');
		// With the permission: identify, but nothing of the admin's.
		expect(html(false, true)).toContain('Identify…');
		expect(html(false, true)).not.toContain('Edit details…');
		expect(html(false, true)).not.toContain('role="separator"');
		expect(html(false, false)).toContain('File details…');
		expect(html(false, false)).not.toContain('Identify');
		expect(html(false, false)).not.toContain('Admin');
	});

	it('is a closed menu button until it is opened', () => {
		const html = render(Menu, { props: { label: 'Download', sections: gear() } }).body;
		expect(html).toContain('aria-haspopup="menu"');
		expect(html).toContain('aria-expanded="false"');
		expect(html).not.toContain('role="menu"');
	});
});

describe('stars and the review dialog', () => {
	const review = (rating_half_stars: number | null, body: string) =>
		({ rating_half_stars, body }) as ReviewInfo;

	it('sets a new rating, and asks before clearing the current one', () => {
		expect(starPick(0, 7)).toBe('set');
		expect(starPick(6, 7)).toBe('set');
		expect(starPick(7, 7)).toBe('confirm-clear');
		expect(starPick(7, 0)).toBe('confirm-clear');
		expect(starPick(0, 0)).toBe('none');
	});

	it('writes a rating and a text together, and deletes a review with neither', () => {
		// Rating first, keeping the text; then the dialog saves the text, keeping the rating.
		expect(reviewWrite(null, 9, '')).toEqual({
			kind: 'put',
			body: { rating_half_stars: 9, body: '' }
		});
		expect(reviewWrite(review(9, ''), 9, '  Good. ')).toEqual({
			kind: 'put',
			body: { rating_half_stars: 9, body: 'Good.' }
		});
		// Clearing the rating keeps the text.
		expect(reviewWrite(review(9, 'Good.'), null, 'Good.')).toEqual({
			kind: 'put',
			body: { rating_half_stars: null, body: 'Good.' }
		});
		expect(reviewWrite(review(9, ''), null, '')).toEqual({ kind: 'delete' });
		expect(reviewWrite(null, null, ' ')).toBeNull();
	});

	it('offers "Skip" after rating, and "Delete review" when editing a text', () => {
		const props = { onsave: () => {}, onclose: () => {}, ondelete: () => {} };
		const prompt = render(ReviewDialog, { props: { ...props, mode: 'prompt', body: '' } }).body;
		expect(prompt).toContain('Write a review? (optional)');
		expect(prompt).toContain('Skip');
		expect(prompt).not.toContain('Delete review');
		const edit = render(ReviewDialog, {
			props: { ...props, mode: 'edit', body: '<b>mine</b>' }
		}).body;
		expect(edit).toContain('Cancel');
		expect(edit).toContain('Delete review');
		expect(edit).toContain('&lt;b>mine&lt;/b>');
	});

	it('folds long reviews only', () => {
		expect(isLongReview('Short and sweet.')).toBe(false);
		expect(isLongReview('a\nb\nc\nd')).toBe(true);
		expect(isLongReview('x'.repeat(300))).toBe(true);
	});
});

describe('the "needs review" filter', () => {
	it('is added around the custom filter', () => {
		expect(withNeedsReview(null, false)).toBeUndefined();
		expect(withNeedsReview('{"kind":"epub"}', false)).toBe('{"kind":"epub"}');
		expect(JSON.parse(withNeedsReview(null, true)!)).toEqual({ match_state: 'needs_review' });
		expect(JSON.parse(withNeedsReview('{"any":[{"tag":"a"}]}', true)!)).toEqual({
			all: [{ match_state: 'needs_review' }, { any: [{ tag: 'a' }] }]
		});
	});
});
