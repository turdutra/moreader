// The names of the genres (ADR 0026): the server sends slugs, the catalog has their names.
import { hasMessage, t } from '../i18n/index.svelte';

export function genreName(slug: string): string {
	const key = `genre.${slug}`;
	// Keys built at run time take no values.
	return hasMessage(key) ? t(key as 'common.cancel') : slug;
}
