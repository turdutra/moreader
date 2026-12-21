// What a list of works looks like after hiding or unhiding some of them (ADR 0014). Hidden works
// are not in the list unless "Show hidden" is on, and then they are marked. Pure and tested.
import { t } from '../i18n/index.svelte';
import type { OrganisedWork } from '../api/organise';

export interface WorkList {
	works: OrganisedWork[];
	total: number;
}

/**
 * The list after `ids` were hidden (`hidden` true) or shown again. With "Show hidden" off, hidden
 * works leave the list and the total shrinks; with it on they stay and are marked.
 */
export function afterHiddenChange(
	list: WorkList,
	ids: readonly number[],
	hidden: boolean,
	showHidden: boolean
): WorkList {
	const changed = new Set(ids);
	if (hidden && !showHidden) {
		const works = list.works.filter((w) => !changed.has(w.id));
		return { works, total: Math.max(0, list.total - (list.works.length - works.length)) };
	}
	return {
		works: list.works.map((w) => (changed.has(w.id) ? { ...w, hidden } : w)),
		total: list.total
	};
}

/** The label of the hide button. */
export function hideLabel(hidden: boolean): string {
	return hidden ? t('common.unhide') : t('common.hide');
}
