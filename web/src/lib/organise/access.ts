// What an admin sets per user (ADR 0014): which libraries, and the highest age rating. Pure and tested.
import { t } from '../i18n/index.svelte';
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

/**
 * The form after the admin picked another age limit (`''` is "No limit"). Giving a user their first
 * limit turns "allow books without an age rating" **off**, like the server does when a request does
 * not say (ADR 0014): a limit that lets unrated books through is rarely what an admin wants. The
 * admin can tick the box again before saving. Changing an existing limit keeps the choice.
 */
export function withMaxAge(form: AccessForm, maxAge: string): AccessForm {
	const first = form.maxAge === '' && maxAge !== '';
	return { ...form, maxAge, allowUnrated: first ? false : form.allowUnrated };
}

/**
 * The body of `PATCH /api/v1/users/{id}` for a form: `null` removes the limit. `allow_unrated` is
 * only sent with a limit (without one it does nothing, and the server keeps the stored value).
 */
export function patchOf(form: AccessForm): UpdateUser {
	return {
		library_access: form.access,
		...(form.access === 'some'
			? { library_ids: [...new Set(form.libraryIds)].sort((a, b) => a - b) }
			: {}),
		max_age_rating: form.maxAge === '' ? null : form.maxAge,
		...(form.maxAge === '' ? {} : { allow_unrated: form.allowUnrated })
	};
}

export function sameForm(a: AccessForm, b: AccessForm): boolean {
	return (
		a.access === b.access &&
		a.maxAge === b.maxAge &&
		(a.maxAge === '' || a.allowUnrated === b.allowUnrated) &&
		(a.access === 'all' ||
			[...a.libraryIds].sort().join(',') === [...b.libraryIds].sort().join(','))
	);
}

/** A line for the user list: "2 of 3 libraries · up to Teen". */
export function accessSummary(access: UserAccess, libraryCount: number): string {
	const libs =
		access.library_access === 'all'
			? t('web.access.allLibraries')
			: t('web.access.someLibraries', { shown: access.library_ids.length, count: libraryCount });
	const age = access.max_age_rating
		? t(access.allow_unrated ? 'web.access.upTo' : 'web.access.upToNoUnrated', {
				rating: access.max_age_rating
			})
		: t('web.access.noAgeLimit');
	return `${libs} · ${age}`;
}

/** What the user list adds after the access summary for one who may not identify (ADR 0022). */
export function identifyNote(canIdentify: boolean): string {
	return canIdentify ? '' : ` · ${t('web.access.cannotIdentify')}`;
}

/** A warning for a form that would leave the user with nothing, or null. */
export function accessWarning(form: AccessForm): string | null {
	if (form.access === 'some' && form.libraryIds.length === 0) return t('web.access.nothingTicked');
	if (form.maxAge !== '' && !form.allowUnrated) return t('web.access.unratedHidden');
	return null;
}
