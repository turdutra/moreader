// The words for the chosen filters: "EPUB, Fantasy".
import { t, intlLocale } from '../i18n/index.svelte';
import { describeCondition, formatName, parseFilterText, READ_STATUSES } from '../organise/filter';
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

/** In the order of the Filter dialog. */
export function filterLabels(
	f: LibraryFilters,
	libraryName?: (id: number) => string,
	shelfName?: (id: number) => string | undefined
): string[] {
	const custom = f.custom ? parseFilterText(f.custom).model : null;
	const shelf = (id: number) => shelfName?.(id) ?? `${t('common.shelf')} #${id}`;
	return [
		...f.shelves.map(shelf),
		...f.statuses.map(statusName),
		...f.formats.map(formatName),
		...f.genres.map(genreName),
		...f.tags,
		...f.languages.map(languageName),
		...f.libraries.map((id) => libraryName?.(id) ?? `${t('common.location')} #${id}`),
		...(f.showHidden ? [t('common.showHidden')] : []),
		...(f.needsReview ? [t('common.needsReview')] : []),
		...(custom
			? custom.conditions.map((c) =>
					describeCondition(c, { library: libraryName, folder: shelfName })
				)
			: f.custom
				? [t('web.library.customFilter')]
				: [])
	];
}
