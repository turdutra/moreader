// What the "Dictionaries" admin section says and offers.
import type { DictionaryChoice, DictionaryJob, DictionarySetup } from '../api/dictionaries';
import type { MenuItem } from '../bookPage';
import { formatBytes } from '../format';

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

export function defaultTargets(lang: string): string[] {
	return hasTranslations(lang) ? ['pt'] : [];
}

export function languageName(setup: DictionarySetup | null, code: string): string {
	const found =
		setup?.languages.find((l) => l.code === code) ?? setup?.targets.find((l) => l.code === code);
	return found?.name ?? code;
}

export function targetNames(setup: DictionarySetup | null, codes: string[]): string {
	return codes.map((code) => languageName(setup, code)).join(', ');
}

/** One line about the job, running or over. */
export function jobText(job: DictionaryJob, name: string): string {
	const count = (n: number) => n.toLocaleString('en');
	switch (job.state) {
		case 'downloading': {
			const done = formatBytes(job.downloaded_bytes);
			const of = job.total_bytes ? ` of ${formatBytes(job.total_bytes)}` : '';
			return `${name}: downloading, ${done}${of}`;
		}
		case 'building':
			return `${name}: building, ${count(job.lines)} lines read, ${count(job.entries)} entries`;
		case 'finishing':
			return `${name}: finishing, ${count(job.entries)} entries`;
		case 'cancelling':
			return `${name}: cancelling…`;
		case 'done':
			return `${name}: installed, ${count(job.entries)} entries.`;
		case 'cancelled':
			return `${name}: cancelled.`;
		case 'failed':
			return `${name}: failed. ${job.error ?? ''}`.trim();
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
	if (choice?.downloadable) items.push({ id: 'rebuild', label: 'Rebuild', disabled: busy });
	if (typeof choice?.server_file_bytes === 'number') {
		items.push({
			id: 'rebuild-file',
			label: 'Rebuild from the file on the server',
			detail: formatBytes(choice.server_file_bytes),
			disabled: busy
		});
	}
	items.push({ id: 'remove', label: 'Remove' });
	return items;
}
