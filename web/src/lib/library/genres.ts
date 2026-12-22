// The names of the genres (ADR 0026): the server sends slugs, the catalog has their names.
import { hasMessage, t } from '../i18n/index.svelte';
import { en } from '../i18n/messages';

export function genreName(slug: string): string {
	const key = `genre.${slug}`;
	// Keys built at run time take no values.
	return hasMessage(key) ? t(key as 'common.cancel') : slug;
}

/** The most genres one book has. */
export const MAX_GENRES = 5;

/** Every genre there is, by the names in the catalog. */
export function allGenres(): string[] {
	return Object.keys(en)
		.filter((key) => key.startsWith('genre.'))
		.map((key) => key.slice('genre.'.length));
}
