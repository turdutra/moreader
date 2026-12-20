// Component tests: render on the server side (no DOM needed) and check the HTML.
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import AppPasswords from './AppPasswords.svelte';
import Cover from './Cover.svelte';
import KindBadge from './KindBadge.svelte';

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
