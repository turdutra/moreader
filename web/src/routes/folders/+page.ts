// The list of folders is a view of the Library now (ADR 0023): `/?view=folders`. A folder's own
// page stays at `/folders/<id>`.
import { redirect } from '@sveltejs/kit';

export function load() {
	redirect(307, '/?view=folders');
}
