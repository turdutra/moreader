import { describe, expect, it } from 'vitest';
import { ApiError } from '../api/client';
import type { Bookmark, UserAccess } from '../api/organise';
import {
	accessSummary,
	identifyNote,
	accessWarning,
	formOf,
	patchOf,
	sameForm,
	withMaxAge,
	type AccessForm
} from './access';
import {
	bookmarkOnPage,
	bookmarkedPages,
	sortBookmarks,
	withBookmark,
	withoutBookmark
} from './bookmarks';
import { sendFailureMessage, waitText } from './send';

const mark = (id: string, page: number | null, created = 0): Bookmark => ({
	id,
	item_id: 1,
	kind: 'bookmark',
	page: page ?? undefined,
	locator: { type: 'comic', page: page ?? 0 } as unknown as Bookmark['locator'],
	created_at: created,
	updated_at: created
});

describe('bookmarks', () => {
	it('sorts by page, then by age, pages unknown last', () => {
		const sorted = sortBookmarks([mark('c', null), mark('b', 9, 2), mark('a', 3), mark('d', 9, 1)]);
		expect(sorted.map((b) => b.id)).toEqual(['a', 'd', 'b', 'c']);
	});

	it('finds the bookmark on a page', () => {
		const list = [mark('a', 3), mark('b', 9)];
		expect(bookmarkOnPage(list, 9)?.id).toBe('b');
		expect(bookmarkOnPage(list, 4)).toBeNull();
		expect([...bookmarkedPages(list)]).toEqual([3, 9]);
	});

	it('adds without a second bookmark on the same page, and removes by id', () => {
		const list = [mark('a', 3), mark('b', 9)];
		expect(withBookmark(list, mark('z', 9)).map((b) => b.id)).toEqual(['a', 'z']);
		expect(withBookmark(list, mark('n', 5)).map((b) => b.id)).toEqual(['a', 'n', 'b']);
		expect(withoutBookmark(list, 'a').map((b) => b.id)).toEqual(['b']);
	});
});

describe('user access form', () => {
	const access: UserAccess = {
		library_access: 'some',
		library_ids: [3, 1],
		max_age_rating: 'Teen',
		allow_unrated: false
	};

	it('round-trips and builds the PATCH body', () => {
		expect(patchOf(formOf(access))).toEqual({
			library_access: 'some',
			library_ids: [1, 3],
			max_age_rating: 'Teen',
			allow_unrated: false
		});
	});

	it('sends no library list for "all", and null and no allow_unrated for no limit', () => {
		expect(patchOf({ access: 'all', libraryIds: [1, 2], maxAge: '', allowUnrated: true })).toEqual({
			library_access: 'all',
			max_age_rating: null
		});
	});

	it('turns "allow unrated" off for a first limit, and keeps it when a limit changes', () => {
		const none: AccessForm = { access: 'all', libraryIds: [], maxAge: '', allowUnrated: true };
		const first = withMaxAge(none, 'Teen');
		expect(first).toMatchObject({ maxAge: 'Teen', allowUnrated: false });
		// the admin ticks the box before saving: that choice is sent and wins
		const ticked = { ...first, allowUnrated: true };
		expect(patchOf(ticked)).toMatchObject({ max_age_rating: 'Teen', allow_unrated: true });
		expect(withMaxAge(ticked, 'PG')).toMatchObject({ maxAge: 'PG', allowUnrated: true });
		expect(withMaxAge(first, 'PG')).toMatchObject({ maxAge: 'PG', allowUnrated: false });
		// back to "No limit": the box keeps its value, and it is not sent
		expect(patchOf(withMaxAge(ticked, ''))).toEqual({
			library_access: 'all',
			max_age_rating: null
		});
	});

	it('knows when nothing changed', () => {
		const form = formOf(access);
		expect(sameForm(form, { ...form, libraryIds: [1, 3] })).toBe(true);
		expect(sameForm(form, { ...form, maxAge: '' })).toBe(false);
		// without a limit the "allow unrated" box does nothing, so it is not a change
		const open = { ...form, maxAge: '' };
		expect(sameForm(open, { ...open, allowUnrated: !open.allowUnrated })).toBe(true);
		expect(sameForm({ ...form, access: 'all' }, { ...form, access: 'all', libraryIds: [] })).toBe(
			true
		);
	});

	it('summarises and warns', () => {
		expect(accessSummary(access, 4)).toBe('2 of 4 libraries · up to Teen, no unrated');
		expect(identifyNote(true)).toBe('');
		expect(identifyNote(false)).toBe(' · cannot identify books');
		expect(accessSummary({ ...access, library_access: 'all', max_age_rating: null }, 4)).toBe(
			'All libraries · no age limit'
		);
		expect(
			accessWarning({ access: 'some', libraryIds: [], maxAge: '', allowUnrated: true })
		).toMatch(/no books at all/);
		expect(
			accessWarning({ access: 'all', libraryIds: [], maxAge: 'PG', allowUnrated: false })
		).toMatch(/without an age rating/);
		expect(
			accessWarning({ access: 'all', libraryIds: [], maxAge: '', allowUnrated: false })
		).toBeNull();
	});
});

describe('send to e-reader messages', () => {
	it('explains the rate limit with the wait', () => {
		const text = sendFailureMessage(new ApiError(429, 'rate_limited', 'slow down', 7200));
		expect(text).toContain('too many');
		expect(text).toContain('2 hours');
	});

	it('explains the other failures', () => {
		expect(sendFailureMessage(new ApiError(413, 'too_large', 'x'))).toMatch(/too big/);
		expect(sendFailureMessage(new ApiError(400, 'unsupported_format', 'x'))).toMatch(/EPUB, PDF/);
		expect(sendFailureMessage(new ApiError(404, 'send_disabled', 'x'))).toMatch(/cannot send mail/);
		expect(sendFailureMessage(new ApiError(404, 'file_missing', 'x'))).toMatch(/not on the server/);
		expect(sendFailureMessage(new ApiError(0, 'network', 'Cannot reach the server.'))).toBe(
			'Cannot reach the server.'
		);
	});

	it('words the wait', () => {
		expect(waitText(null)).toBe('Try again later.');
		expect(waitText(30)).toBe('Try again in 30 seconds.');
		expect(waitText(600)).toBe('Try again in 10 minutes.');
		expect(waitText(3600)).toBe('Try again in 60 minutes.');
		expect(waitText(7200)).toBe('Try again in 2 hours.');
	});
});
