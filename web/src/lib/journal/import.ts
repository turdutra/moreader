// What the import dialog says about a preview: the numbers first.
import type { ImportCounts, ImportLine } from '../api/imports';
import { t, type MessageKey } from '../i18n/index.svelte';

/** How many lines of the file the folded list shows. */
export const LINES_SHOWN = 200;

/** The sentences above the button, leaving out what is zero. */
export function countLines(c: ImportCounts): string[] {
	const where: [number, MessageKey][] = [
		[c.library, 'common.imports.inLibrary'],
		[c.new, 'common.imports.notInLibrary'],
		[c.already_there, 'common.imports.alreadyThere'],
		[c.nothing, 'common.imports.leftOut'],
		[c.age_limit, 'common.imports.ageLimit'],
		[c.unreadable, 'common.imports.unreadable']
	];
	return [
		t('common.imports.linesInFile', { count: c.lines }),
		...where.filter(([n]) => n > 0).map(([n, key]) => t(key, { count: n }))
	];
}

/** What would be written. Empty: there is nothing to import. */
export function addedLines(c: ImportCounts): string[] {
	const added: [number, MessageKey][] = [
		[c.reads, 'common.imports.reads'],
		[c.reviews, 'common.imports.reviews'],
		[c.shelved, 'common.imports.shelved']
	];
	return added.filter(([n]) => n > 0).map(([n, key]) => t(key, { count: n }));
}

const STATES: Record<ImportLine['state'], MessageKey> = {
	library: 'common.imports.stateLibrary',
	new: 'common.imports.stateNew',
	already_there: 'common.imports.stateAlready',
	nothing: 'common.imports.stateNothing',
	age_limit: 'common.imports.stateAge',
	unreadable: 'common.imports.stateUnreadable'
};

const PROBLEMS: Record<NonNullable<ImportLine['problem']>, MessageKey> = {
	no_title: 'common.imports.problemNoTitle',
	not_text: 'common.imports.problemNotText',
	broken: 'common.imports.problemBroken'
};

/** How one line was matched, with the book of the library or why it cannot be read. */
export function lineState(line: ImportLine): string {
	const state = t(STATES[line.state]);
	if (line.problem) return `${state}: ${t(PROBLEMS[line.problem])}`;
	return line.work_title ? `${state}: ${line.work_title}` : state;
}

export const sourceName = (source: 'goodreads' | 'storygraph'): string =>
	source === 'goodreads' ? 'Goodreads' : 'StoryGraph'; // i18n-ignore
