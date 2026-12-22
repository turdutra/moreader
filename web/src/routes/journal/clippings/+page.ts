// The Clippings view is gone (ADR 0023, amendment): each book keeps its own.
import { redirect } from '@sveltejs/kit';

export function load() {
	redirect(307, '/journal');
}
