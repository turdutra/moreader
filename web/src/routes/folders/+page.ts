// The list of folders is gone (ADR 0036): shelves are in the Library's Filter button.
import { redirect } from '@sveltejs/kit';

export function load() {
	redirect(307, '/');
}
