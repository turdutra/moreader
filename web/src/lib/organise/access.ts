// What an admin sets per user (ADR 0014): which libraries, and the highest age rating. Pure and tested.
import type { LibraryAccess, UpdateUser, UserAccess } from '../api/organise';

export interface AccessForm {
	access: LibraryAccess;
	libraryIds: number[];
	/** Empty: no limit. */
	maxAge: string;
	allowUnrated: boolean;
}

export function formOf(access: UserAccess): AccessForm {
	return {
		access: access.library_access,
		libraryIds: [...access.library_ids],
		maxAge: access.max_age_rating ?? '',
		allowUnrated: access.allow_unrated
	};
}

/** The body of `PATCH /api/v1/users/{id}` for a form: everything is sent, `null` removes the limit. */
export function patchOf(form: AccessForm): UpdateUser {
	return {
		library_access: form.access,
		...(form.access === 'some'
			? { library_ids: [...new Set(form.libraryIds)].sort((a, b) => a - b) }
			: {}),
		max_age_rating: form.maxAge === '' ? null : form.maxAge,
		allow_unrated: form.allowUnrated
	};
}

export function sameForm(a: AccessForm, b: AccessForm): boolean {
	return (
		a.access === b.access &&
		a.maxAge === b.maxAge &&
		a.allowUnrated === b.allowUnrated &&
		(a.access === 'all' ||
			[...a.libraryIds].sort().join(',') === [...b.libraryIds].sort().join(','))
	);
}

/** A line for the user list: "2 of 3 libraries · up to Teen". */
export function accessSummary(access: UserAccess, libraryCount: number): string {
	const libs =
		access.library_access === 'all'
			? 'All libraries'
			: `${access.library_ids.length} of ${libraryCount} ${libraryCount === 1 ? 'library' : 'libraries'}`;
	const age = access.max_age_rating
		? `up to ${access.max_age_rating}${access.allow_unrated ? '' : ', no unrated'}`
		: 'no age limit';
	return `${libs} · ${age}`;
}

/** A warning for a form that would leave the user with nothing, or null. */
export function accessWarning(form: AccessForm): string | null {
	if (form.access === 'some' && form.libraryIds.length === 0)
		return 'No library is ticked: this user will see no books at all.';
	if (form.maxAge !== '' && !form.allowUnrated)
		return 'Books without an age rating are hidden from this user too.';
	return null;
}
