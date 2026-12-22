// What the "Dictionaries" admin section says and offers.
import type { DictionaryChoice, DictionaryJob, DictionarySetup } from '../api/dictionaries';
import type { MenuItem } from '../bookPage';
import { formatBytes } from '../format';
import { intlLocale, locale, t } from '../i18n/index.svelte';
import { languageName as ownName } from './language';

/** Is the job still going (also while it is being cancelled)? */
export function isActive(job: DictionaryJob | null | undefined): boolean {
	return (
		!!job && ['downloading', 'building', 'finishing', 'cancelling'].includes(job.state as string)
	);
}

/** Wiktionary has translation tables only on its English words. */
export function hasTranslations(lang: string): boolean {
	return lang === 'en';
}

/** The languages a new dictionary shows its words in: only those the admin ticked (ADR 0020). */
export function targetsFor(lang: string, ticked: string[]): string[] {
	return hasTranslations(lang) ? [...ticked] : [];
}

/**
 * The name of a language: the server's in English; in another language the browser's, with the
 * capital a list entry has.
 */
export function languageName(setup: DictionarySetup | null, code: string): string {
	const found =
		setup?.languages.find((l) => l.code === code) ?? setup?.targets.find((l) => l.code === code);
	if (locale() === 'en') return found?.name ?? code;
	const name = ownName(code);
	return name === code ? (found?.name ?? code) : name.charAt(0).toUpperCase() + name.slice(1);
}

export function targetNames(setup: DictionarySetup | null, codes: string[]): string {
	return codes.map((code) => languageName(setup, code)).join(', ');
}

/** One line about the job, running or over. `job.error` is the server's own text (English). */
export function jobText(job: DictionaryJob, name: string): string {
	const count = (n: number) => n.toLocaleString(intlLocale());
	switch (job.state) {
		case 'downloading': {
			const done = formatBytes(job.downloaded_bytes);
			return job.total_bytes
				? t('web.dictionaries.downloadingOf', { name, done, total: formatBytes(job.total_bytes) })
				: t('web.dictionaries.downloading', { name, done });
		}
		case 'building':
			return t('web.dictionaries.building', {
				name,
				lines: count(job.lines),
				entries: count(job.entries)
			});
		case 'finishing':
			return t('web.dictionaries.finishing', { name, entries: count(job.entries) });
		case 'cancelling':
			return t('web.dictionaries.cancelling', { name });
		case 'done':
			return t('web.dictionaries.installed', { name, entries: count(job.entries) });
		case 'cancelled':
			return t('web.dictionaries.cancelled', { name });
		case 'failed':
			return job.error
				? t('web.dictionaries.failed', { name, error: job.error })
				: t('web.dictionaries.failedPlain', { name });
		default:
			return name;
	}
}

/** How much of the download is done (0 to 1); `null` when that is not known. */
export function downloadFraction(job: DictionaryJob): number | null {
	if (job.state !== 'downloading' || !job.total_bytes) return null;
	return Math.min(1, job.downloaded_bytes / job.total_bytes);
}

/** The actions of an installed dictionary. */
export function installedActions(choice: DictionaryChoice | undefined, busy: boolean): MenuItem[] {
	const items: MenuItem[] = [];
	if (choice?.downloadable)
		items.push({ id: 'rebuild', label: t('web.dictionaries.rebuild'), disabled: busy });
	if (choice && hasTranslations(choice.code))
		items.push({ id: 'languages', label: t('web.dictionaries.changeLanguages'), disabled: busy });
	if (typeof choice?.server_file_bytes === 'number') {
		items.push({
			id: 'rebuild-file',
			label: t('web.dictionaries.rebuildFile'),
			detail: formatBytes(choice.server_file_bytes),
			disabled: busy
		});
	}
	items.push({ id: 'remove', label: t('common.remove') });
	return items;
}
