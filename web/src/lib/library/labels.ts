// The words for the chosen filters: "EPUB, Fantasy".
import { t, intlLocale } from '../i18n/index.svelte';
import { describeCondition, kindName, parseFilterText, READ_STATUSES } from '../organise/filter';
import type { LibraryFilters, StatusChoice } from './filters';
import { genreName } from './genres';

/** A language code in the words of the app's language (the code when unknown). */
export function languageName(code: string): string {
	try {
		return new Intl.DisplayNames([intlLocale()], { type: 'language' }).of(code) ?? code;
	} catch {
		return code;
	}
}

export function statusName(status: StatusChoice): string {
	if (status === 'unread') return t('web.library.notStarted');
	const found = READ_STATUSES.find((s) => s.value === status);
	return found ? t(found.label) : status;
}

export function filterLabels(f: LibraryFilters, libraryName?: (id: number) => string): string[] {
	const custom = f.custom ? parseFilterText(f.custom).model : null;
	return [
		...f.formats.map(kindName),
		...f.genres.map(genreName),
		...f.tags,
		...f.statuses.map(statusName),
		...f.libraries.map((id) => libraryName?.(id) ?? `${t('common.library')} #${id}`),
		...f.languages.map(languageName),
		...(f.showHidden ? [t('common.showHidden')] : []),
		...(f.needsReview ? [t('common.needsReview')] : []),
		...(custom
			? custom.conditions.map((c) => describeCondition(c, { library: libraryName }))
			: f.custom
				? [t('web.library.customFilter')]
				: [])
	];
}
