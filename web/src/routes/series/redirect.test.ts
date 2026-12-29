import { isRedirect } from '@sveltejs/kit';
import { describe, expect, it } from 'vitest';
import { load } from './+page';

function target(address: string): string {
	try {
		load({ url: new URL(address, 'http://x') } as Parameters<typeof load>[0]);
	} catch (e) {
		if (isRedirect(e)) return e.location;
		throw e;
	}
	return '';
}

describe('/series', () => {
	it('opens Books, with search, sort and filters', () => {
		expect(target('/series')).toBe('/');
		expect(target('/series?q=dune&sort=-name&format=audio')).toBe(
			'/?q=dune&sort=-title&format=audio'
		);
		expect(target('/series?sort=added')).toBe('/?sort=added');
	});
});
