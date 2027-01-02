// The one line of a series page about what there is of it and what is missing (ADR 0039). Pure.
import type { SeriesDetail } from './api/comics';
import { t } from './i18n/index.svelte';

export type Completeness = NonNullable<SeriesDetail['completeness']>;

/** More gaps than this are cut off: it is one line. */
const MAX_LISTED = 8;

/** "5", "5 and 7–9", "5, 7–9 and 12". */
function list(items: string[]): string {
	if (items.length > MAX_LISTED) return `${items.slice(0, MAX_LISTED).join(', ')}, …`;
	const last = items[items.length - 1] ?? '';
	if (items.length < 2) return last;
	return t('common.completeness.listLast', { first: items.slice(0, -1).join(', '), last });
}

/** "12 of 14 volumes · missing 5 and 7–9 · finished", or null with nothing certain to say. */
export function completenessLine(c: Completeness | null | undefined): string | null {
	if (!c) return null;
	const volumes = c.total_volumes;
	const chapters = c.total_chapters;
	// The total of what is counted; without that, whichever there is.
	const counted = c.unit === 'volume' ? volumes : c.unit === 'chapter' ? chapters : null;
	const count = counted ?? volumes ?? chapters;
	const total =
		count === null || count === undefined
			? null
			: t(count === counted ? unitKey(c.unit) : volumes !== null ? VOLUMES : CHAPTERS, { count });
	const parts: string[] = [];
	if (total !== null) {
		const have = typeof c.have === 'number' && typeof counted === 'number' ? c.have : null;
		parts.push(have === null ? total : t('common.completeness.have', { have, total }));
	}
	if (c.missing.length > 0) {
		parts.push(t('common.completeness.missing', { list: list(c.missing) }));
	}
	if (c.status) parts.push(t(STATUS[c.status]));
	return parts.length > 0 ? parts.join(' · ') : null;
}

const VOLUMES = 'common.completeness.volumes';
const CHAPTERS = 'common.completeness.chapters';

function unitKey(unit: Completeness['unit']) {
	return unit === 'chapter' ? CHAPTERS : VOLUMES;
}

const STATUS = {
	ongoing: 'common.completeness.ongoing',
	finished: 'common.completeness.finished',
	hiatus: 'common.completeness.hiatus',
	cancelled: 'common.completeness.cancelled'
} as const;
