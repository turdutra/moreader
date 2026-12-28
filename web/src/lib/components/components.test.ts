// Component tests: render on the server side (no DOM needed) and check the HTML.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import type { LoadedItem } from '../bookPage';
import CandidateCard from './CandidateCard.svelte';
import AppPasswords from './AppPasswords.svelte';
import AuthForm from './AuthForm.svelte';
import Cover from './Cover.svelte';
import UserSecurity from './UserSecurity.svelte';
import KindBadge from './KindBadge.svelte';
import DeleteBookDialog from './DeleteBookDialog.svelte';
import QuarantineList from './QuarantineList.svelte';
import TrashList from './TrashList.svelte';

describe('KindBadge', () => {
	it('says ebook, audiobook or both', () => {
		expect(render(KindBadge, { props: { kinds: ['epub'] } }).body).toContain('>ebook<');
		expect(render(KindBadge, { props: { kinds: ['pdf', 'epub'] } }).body).toContain('>ebook<');
		expect(render(KindBadge, { props: { kinds: ['audio'] } }).body).toContain('>audiobook<');
		expect(render(KindBadge, { props: { kinds: ['epub', 'audio'] } }).body).toContain('>both<');
	});

	it('flags a missing work', () => {
		const html = render(KindBadge, { props: { kinds: ['epub'], missing: true } }).body;
		expect(html).toContain('missing-badge');
		expect(render(KindBadge, { props: { kinds: ['epub'] } }).body).not.toContain('missing-badge');
	});
});

describe('Cover', () => {
	it('shows the image of the work when it has a cover', () => {
		const html = render(Cover, {
			props: { workId: 7, title: 'Dune', hasCover: true }
		}).body;
		expect(html).toContain('src="/api/v1/works/7/cover?size=thumb"');
		expect(html).toContain('loading="lazy"');
	});

	it('shows title and author on a placeholder without a cover, as text', () => {
		const html = render(Cover, {
			props: { workId: 7, title: '<b>Dune</b>', by: 'Frank Herbert', hasCover: false }
		}).body;
		expect(html).not.toContain('<img');
		expect(html).not.toContain('<b>Dune'); // escaped, never HTML
		expect(html).toContain('&lt;b>Dune&lt;/b>');
		expect(html).toContain('Frank Herbert');
	});
});

describe('Cover version', () => {
	it('adds the version so a changed cover is fetched again', () => {
		const html = render(Cover, {
			props: { workId: 7, title: 'Dune', hasCover: true, version: 1700000000 }
		}).body;
		expect(html).toContain('src="/api/v1/works/7/cover?size=thumb&amp;v=1700000000"');
	});
});

describe('CandidateCard', () => {
	const candidate = {
		provider: 'openlibrary',
		external_id: 'OL1W',
		score: 0.934,
		title: '<script>alert(1)</script>',
		subtitle: 'A subtitle',
		authors: ['Frank Herbert'],
		narrators: ['Scott Brick'],
		series: 'Dune Chronicles',
		series_index: 1,
		description: '<img src=x onerror=alert(1)>',
		language: 'en',
		published_year: 1965,
		isbn: '9780441172719',
		asin: null,
		cover_url: '/api/v1/candidates/cover?work_id=1&provider=openlibrary&external_id=OL1W'
	};

	it('shows what a person compares: title, people, series, year, score', () => {
		const html = render(CandidateCard, { props: { candidate, onuse: () => {} } }).body;
		expect(html).toContain('93%');
		expect(html).toContain('Frank Herbert');
		expect(html).toContain('Narrated by Scott Brick');
		expect(html).toContain('Dune Chronicles #1');
		expect(html).toContain('1965 · Open Library · en');
		expect(html).toContain('ISBN 9780441172719');
		expect(html).toContain('Use this');
		// The cover comes from this server, never straight from a provider.
		expect(html).toContain('src="/api/v1/candidates/cover?');
	});

	it('shows provider text as text, never as HTML', () => {
		const html = render(CandidateCard, { props: { candidate, onuse: () => {} } }).body;
		expect(html).not.toContain('<script>alert');
		expect(html).not.toContain('<img src=x');
		expect(html).toContain('&lt;script>alert(1)&lt;/script>');
	});

	it('says "no cover" when there is none', () => {
		const html = render(CandidateCard, {
			props: { candidate: { ...candidate, cover_url: null }, onuse: () => {} }
		}).body;
		expect(html).toContain('no cover');
		expect(html).not.toContain('<img');
	});
});

describe('AppPasswords', () => {
	it('explains the addresses of the OPDS catalogue and the sync server', () => {
		const html = render(AppPasswords, {}).body;
		expect(html).toContain('Apps and devices');
		expect(html).toContain('Custom sync');
		expect(html).toContain('OPDS');
		expect(html).toContain('Create app password');
		// Nothing is shown before a password is made.
		expect(html).not.toContain('shown only once');
	});
});

describe('AuthForm', () => {
	const props = {
		title: 'Welcome',
		submitLabel: 'Go',
		onsubmit: async () => {},
		describe: String
	};

	it('asks for the setup code only on the setup page, and says where to find it', () => {
		const setup = render(AuthForm, { props: { ...props, setupCode: true } }).body;
		expect(setup).toContain('name="setup_code"');
		expect(setup).toContain('setup-code.txt');
		expect(setup).toContain('docker logs moreader');
		expect(render(AuthForm, { props }).body).not.toContain('setup_code');
	});
});

describe('UserSecurity', () => {
	const user = { id: 3, username: 'kid' };

	it('asks before resetting a password, with a generated one by default', () => {
		const html = render(UserSecurity, {
			props: { user, action: 'reset', onclose: () => {} }
		}).body;
		expect(html).toContain('Set a new password for kid');
		expect(html).toContain('Generate a temporary password');
		expect(html).toContain('Also revoke their app passwords');
		expect(html).not.toContain('type="password"');
	});

	it('asks before signing a user out', () => {
		const html = render(UserSecurity, {
			props: { user, action: 'sign-out', onclose: () => {} }
		}).body;
		expect(html).toContain('Sign kid out on every device?');
		expect(html).not.toContain('temporary');
	});
});

describe('QuarantineList', () => {
	it('names each file with its library and reason, and offers a retry', () => {
		const html = render(QuarantineList, {
			props: {
				files: [
					{
						id: 3,
						library_id: 1,
						library: 'Books',
						path: 'Author/<b>.pdf',
						reason: 'crashed_scanner' as const,
						message: 'crashed the scanner',
						since: 1700000000
					}
				],
				onretry: () => {}
			}
		}).body;
		expect(html).toContain('Books');
		expect(html).toContain('Author/&lt;b>.pdf'); // a file name is text, never HTML
		expect(html).toContain('crashed the scanner');
		expect(html).toContain('Retry');
	});
});

describe('deleting a book', () => {
	const item = (id: number, kind: string, path: string) =>
		({
			item: { id, kind, missing: false, deletable: true },
			files: [{ id, path, size: 2048, missing: false }],
			error: null,
			progress: null
		}) as unknown as LoadedItem;
	const dialog = (items: LoadedItem[]) =>
		render(DeleteBookDialog, {
			props: { title: 'Dune', items, ondeleted: () => {}, onclose: () => {} }
		}).body;

	it('names the file of the only format and can be confirmed', () => {
		const html = dialog([item(1, 'epub', 'Herbert/<Dune>.epub')]);
		expect(html).toContain('Delete “Dune”?');
		expect(html).toContain('Herbert/&lt;Dune>.epub');
		expect(html).toContain('disappears for every user');
		expect(html).not.toContain('type="radio"');
		expect(html).toMatch(/<button class="btn danger[^>]*type="submit">/);
	});

	it('asks what to delete when there are several formats, and chooses nothing', () => {
		const html = dialog([item(1, 'epub', 'a.epub'), item(2, 'pdf', 'a.pdf')]);
		expect(html.match(/type="radio"/g)).toHaveLength(3);
		expect(html).not.toContain('a.pdf');
		expect(html).toMatch(/<button class="btn danger[^>]*disabled/);
	});
});

describe('TrashList', () => {
	const entry = {
		id: 1,
		title: 'Dune',
		kind: 'epub' as const,
		library_id: 1,
		library: 'Books',
		can_change: true,
		files: [{ path: 'Dune.epub', size: 2048 }],
		size: 2048,
		deleted_at: 1_700_000_000,
		deleted_by: 'arthur',
		expires_at: 1_700_000_000 + 30 * 86_400
	};
	const list = (over: object) =>
		render(TrashList, {
			props: {
				entries: [{ ...entry, ...over }],
				now: 1_700_000_000 + 86_400,
				onrestore: () => {},
				ondelete: () => {}
			}
		}).body;

	it('says what, who and how long, with the two actions', () => {
		const html = list({});
		for (const text of ['Dune', 'Books', 'Deleted by arthur', '29 days left', 'Dune.epub'])
			expect(html).toContain(text);
		expect(html).toContain('Restore');
		expect(html).toContain('Delete for good');
	});

	it('has no actions while the library does not allow them', () => {
		const html = list({ can_change: false, deleted_by: null });
		expect(html).toContain('does not allow deleting any more');
		expect(html).not.toContain('<button');
		expect(html).not.toContain('days left');
	});
});
