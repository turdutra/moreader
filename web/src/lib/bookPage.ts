// The state behind the buttons of the book page: which format "Read" opens and how it is
// labelled, the entries of the Download, Status and gear menus, what a click on a star means, and
// what saving a review sends. Pure and tested; the components only draw it.
import { t } from './i18n/index.svelte';
import type { ReviewInfo, ReadInfo, ReadStatus, CreateReadRequest } from './api/reviews';
import type { ProgressInfo } from './api/progress';
import type { FileInfo, ItemInfo } from './api/works';
import { basename, formatBytes, formatClock } from './format';
import { STATUS_LABELS } from './history';
import { kindLabel, readerFor } from './reader/route';

export interface LoadedItem {
	item: ItemInfo;
	files: FileInfo[];
	error: string | null;
	/** My position in this item, if I started it. */
	progress: ProgressInfo | null;
}

// --- menus ----------------------------------------------------------------------------------------

export interface MenuItem {
	id: string;
	label: string;
	/** Said after the label, quieter: a progress, a size. */
	detail?: string;
	/** What `detail` means, for who cannot see it (an arrow). */
	spoken?: string;
	/** A link instead of a button. */
	href?: string;
	/** The link is a file of the API to save. */
	download?: boolean;
	/** A choice that is made (`menuitemradio`); left out for a plain action. */
	checked?: boolean;
	/** `checked` is a switch of its own (`menuitemcheckbox`), not one of a set. */
	toggle?: boolean;
	disabled?: boolean;
}

export interface MenuSection {
	id: string;
	/** Said above the section (and as its accessible name). */
	label?: string;
	items: MenuItem[];
}

// --- Read / Listen --------------------------------------------------------------------------------

/** Same threshold as the server's Continue row (db::progress::FINISHED_PERCENT). */
export const FINISHED_PERCENT = 99;

export function inProgress(progress: ProgressInfo | null): boolean {
	return progress !== null && progress.percent > 0 && progress.percent < FINISHED_PERCENT;
}

export interface Format {
	item: ItemInfo;
	progress: ProgressInfo | null;
	/** "EPUB", "Audiobook"; numbered when a book has two of a kind. */
	label: string;
	audio: boolean;
}

/** The order in which a format is offered when none was used yet. */
const PREFERENCE = ['epub', 'pdf', 'comic', 'mobi', 'fb2', 'audio'];

const rank = (kind: string): number => {
	const at = PREFERENCE.indexOf(kind);
	return at < 0 ? PREFERENCE.length : at;
};

/** Every format of the book, in the order of preference. */
export function formatsOf(items: LoadedItem[]): Format[] {
	const sorted = [...items].sort(
		(a, b) => rank(a.item.kind) - rank(b.item.kind) || a.item.id - b.item.id
	);
	const count = new Map<string, number>();
	for (const { item } of sorted) count.set(item.kind, (count.get(item.kind) ?? 0) + 1);
	const seen = new Map<string, number>();
	return sorted.map(({ item, progress }) => {
		const n = (seen.get(item.kind) ?? 0) + 1;
		seen.set(item.kind, n);
		const name = kindLabel(item.kind);
		return {
			item,
			progress,
			label: (count.get(item.kind) ?? 0) > 1 ? `${name} ${n}` : name,
			audio: readerFor(item.kind) === 'audio'
		};
	});
}

/**
 * The format the main button opens: the one used last, else the first in order of preference.
 * A format whose files are gone is never chosen.
 */
export function primaryFormat(formats: Format[]): Format | null {
	const usable = formats.filter((f) => !f.item.missing);
	let last: Format | null = null;
	for (const f of usable) {
		if (f.progress && (!last?.progress || f.progress.updated_at > last.progress.updated_at))
			last = f;
	}
	return last ?? usable[0] ?? null;
}

/** The buttons of the book page: one to read and one to listen, each when the book has that. */
export function mainFormats(formats: Format[]): Format[] {
	return [
		primaryFormat(formats.filter((f) => !f.audio)),
		primaryFormat(formats.filter((f) => f.audio))
	].filter((f) => f !== null);
}

/**
 * "Read", "Listen", "Continue at 42%", "Continue at 1:02:05"; Pause / Resume while loaded. Of two
 * buttons (`both`) each says what it does: "Read · 42%", "Listen · 1:02:05".
 */
export function primaryLabel(
	format: Format,
	player: { itemId: number | null; ready: boolean; playing: boolean },
	both = false
): string {
	const { progress, audio, item } = format;
	if (audio && player.ready && player.itemId === item.id)
		return player.playing ? t('common.pause') : t('common.resume');
	if (progress && inProgress(progress)) {
		const where =
			audio && progress.position_s
				? formatClock(progress.position_s)
				: `${Math.round(progress.percent)}%`;
		if (!both) return t('common.continueAt', { where });
		return audio ? t('common.listenAt', { where }) : t('common.readAt', { where });
	}
	return audio ? t('common.listen') : t('common.read');
}

/** How far a format is, for the list of formats. */
export function progressText(format: Format): string {
	const { item, progress, audio } = format;
	if (item.missing) return t('common.missing');
	if (!progress || progress.percent <= 0) return t('web.book.notStarted');
	if (progress.percent >= FINISHED_PERCENT) return t('web.book.finished');
	const percent = `${Math.round(progress.percent)}%`;
	return audio && progress.position_s
		? `${formatClock(progress.position_s)} · ${percent}`
		: percent;
}

/**
 * The entries behind the ▾ of the Read button: the formats when there are several, and "Just look"
 * (ADR 0039) in `primary`. `readHref` is the reader's address of an item.
 */
export function formatSections(
	formats: Format[],
	readHref: (itemId: number) => string,
	primary: Format | null = null
): MenuSection[] {
	const sections: MenuSection[] = [
		{
			id: 'formats',
			items: formats.map((f) => ({
				id: `format:${f.item.id}`,
				label: f.label,
				detail: progressText(f),
				disabled: f.item.missing,
				href: f.audio || f.item.missing ? undefined : readHref(f.item.id)
			}))
		}
	];
	if (!primary) return sections;
	const look: MenuSection = {
		id: 'look',
		items: [
			{
				id: `look:${primary.item.id}`,
				label: t('common.justLook'),
				disabled: primary.item.missing,
				href:
					primary.audio || primary.item.missing ? undefined : `${readHref(primary.item.id)}?look=1`
			}
		]
	};
	return formats.length > 1 ? [...sections, look] : [look];
}

// --- Download -------------------------------------------------------------------------------------

/**
 * One entry per file that can be downloaded, with its size, then "Send to e-reader…" when the
 * server can send and a file is of a kind an e-reader takes.
 */
export function downloadSections(
	items: LoadedItem[],
	options: { fileHref: (fileId: number) => string; send: boolean }
): MenuSection[] {
	const files = items.flatMap((i) => i.files.filter((f) => !f.missing));
	const sections: MenuSection[] = [
		{
			id: 'files',
			items: files.map((f) => ({
				id: `file:${f.id}`,
				label: basename(f.path),
				detail: formatBytes(f.size),
				href: options.fileHref(f.id),
				download: true
			}))
		}
	];
	if (options.send)
		sections.push({ id: 'send', items: [{ id: 'send', label: t('common.sendToEreader') }] });
	return sections.filter((s) => s.items.length > 0);
}

// --- Status ---------------------------------------------------------------------------------------

const STATUSES: readonly ReadStatus[] = ['want', 'reading', 'finished', 'abandoned'];

/** The status of the latest read (the server lists reads newest first). */
export function currentStatus(reads: ReadInfo[]): ReadStatus | null {
	return reads[0]?.status ?? null;
}

export function statusLabel(status: ReadStatus | null): string {
	return status ? t(STATUS_LABELS[status]) : t('common.status');
}

export function statusSections(status: ReadStatus | null): MenuSection[] {
	return [
		{
			id: 'status',
			items: STATUSES.map((s) => ({
				id: `status:${s}`,
				label: t(STATUS_LABELS[s]),
				checked: status === s
			}))
		},
		{ id: 'history', items: [{ id: 'history', label: t('common.readingHistory') }] }
	];
}

export type StatusChange =
	| { kind: 'create'; body: CreateReadRequest }
	| { kind: 'update'; id: number; body: CreateReadRequest }
	| null;

/**
 * What choosing a status does. An open read (want or reading) is moved on; otherwise a new read
 * is started. Finishing and abandoning set today's date. `null`: nothing to change.
 */
export function statusChange(status: ReadStatus, reads: ReadInfo[], today: string): StatusChange {
	const open = reads.find((r) => r.status === 'want' || r.status === 'reading') ?? null;
	if (open?.status === status) return null;
	const latest = reads[0];
	// Choosing "Finished" twice on one day must not count the book twice.
	if (!open && latest?.status === status && latest.finished_on === today) return null;
	let body: CreateReadRequest;
	if (status === 'want') body = { status };
	else if (status === 'reading') body = { status, started_on: today };
	else body = { status, finished_on: today };
	return open ? { kind: 'update', id: open.id, body } : { kind: 'create', body };
}

// --- the gear -------------------------------------------------------------------------------------

export interface GearState {
	admin: boolean;
	/** The viewer may identify this book (ADR 0022): admins, and users with the permission. */
	identify: boolean;
	/** The server has hiding (ADR 0014). */
	organise: boolean;
	/** The server has highlights and notes (ADR 0020). */
	annotations: boolean;
	hidden: boolean;
	hasReview: boolean;
	/** How many formats the book has. */
	formats: number;
	/** At least one format may be deleted (admins, ADR 0030). */
	deletable: boolean;
	/** Files of this book the scanner set aside (admins). */
	quarantined: { id: number; path: string }[];
	/** The ebook can be prepared to follow the audiobook (admins, ADR 0040). */
	followVoice?: boolean;
}

/**
 * The one menu of the book: what everyone may do, then what an admin may do. "Identify" is in the
 * first for whoever has the permission; the second section is only there for admins. (The server
 * checks every route itself.)
 */
export function gearSections(state: GearState): MenuSection[] {
	const mine: MenuItem[] = [];
	if (state.organise)
		mine.push({ id: 'hide', label: state.hidden ? t('common.unhide') : t('common.hide') });
	mine.push({
		id: 'review',
		label: state.hasReview ? t('common.editReview') : t('common.writeReview')
	});
	if (state.annotations) mine.push({ id: 'notes', label: t('common.notesAndHighlights') });
	mine.push({ id: 'details', label: t('common.fileDetails') });
	if (state.identify) mine.push({ id: 'identify', label: t('common.identify') });
	const sections: MenuSection[] = [{ id: 'mine', items: mine }];
	if (state.admin) {
		const admin: MenuItem[] = [{ id: 'edit', label: t('common.editDetails') }];
		if (state.formats > 1) admin.push({ id: 'split', label: t('web.book.splitFormat') });
		if (state.followVoice) admin.push({ id: 'follow', label: t('web.follow.menu') });
		admin.push(
			{ id: 'merge', label: t('web.book.mergeInto') },
			{ id: 'rematch', label: t('common.matchAgain') }
		);
		for (const q of state.quarantined) {
			admin.push({
				id: `retry:${q.id}`,
				label: t('web.book.retrySetAside'),
				detail: basename(q.path)
			});
		}
		if (state.deletable) admin.push({ id: 'delete', label: t('common.deleteBook') });
		sections.push({ id: 'admin', label: t('common.admin'), items: admin });
	}
	return sections;
}

// --- deleting (ADR 0030) --------------------------------------------------------------------------

export interface DeleteChoice {
	/** `all`, or the item's id. */
	id: string;
	label: string;
	itemIds: number[];
	/** Nothing of the book is left after it. */
	whole: boolean;
	/** The files on disk that move to the trash. */
	files: FileInfo[];
	/** Bytes. */
	size: number;
	/** Its files could not be listed: do not delete what cannot be shown. */
	error: string | null;
}

/**
 * What of a book may be deleted: the whole book (if every format may), then each format of
 * several. With `only`, that one item and nothing else.
 */
export function deleteChoices(items: LoadedItem[], only?: number): DeleteChoice[] {
	const choice = (id: string, label: string, of: LoadedItem[]): DeleteChoice => {
		const files = of.flatMap((i) => i.files.filter((f) => !f.missing));
		return {
			id,
			label,
			itemIds: of.map((i) => i.item.id),
			whole: of.length === items.length,
			files,
			size: files.reduce((sum, f) => sum + f.size, 0),
			error: of.find((i) => i.error !== null)?.error ?? null
		};
	};
	if (only !== undefined) {
		return items
			.filter((i) => i.item.id === only && i.item.deletable)
			.map((i) => choice(String(only), i.files[0]?.path ?? '', [i]));
	}
	const choices: DeleteChoice[] = [];
	if (items.length > 0 && items.every((i) => i.item.deletable))
		choices.push(choice('all', t('common.deleteWholeBook'), items));
	if (items.length > 1)
		for (const f of formatsOf(items)) {
			if (!f.item.deletable) continue;
			const of = items.filter((i) => i.item.id === f.item.id);
			choices.push(choice(String(f.item.id), f.label, of));
		}
	return choices;
}

// --- rating and review ----------------------------------------------------------------------------

/** A click (or Enter) on `picked` half stars when the rating is `current` (0: none). */
export function starPick(current: number, picked: number): 'set' | 'confirm-clear' | 'none' {
	if (picked === 0) return current === 0 ? 'none' : 'confirm-clear';
	return picked === current ? 'confirm-clear' : 'set';
}

export type ReviewWrite =
	| { kind: 'put'; body: { rating_half_stars: number | null; body: string } }
	| { kind: 'delete' }
	| null;

/**
 * What to send so that the review becomes this rating and this text. A review needs one of the
 * two: with neither it is deleted (or there is nothing to do).
 */
export function reviewWrite(
	review: ReviewInfo | null,
	rating: number | null,
	body: string
): ReviewWrite {
	const text = body.trim();
	if (rating === null && text === '') return review ? { kind: 'delete' } : null;
	return { kind: 'put', body: { rating_half_stars: rating, body: text } };
}

/** Is a review long enough to be folded away? */
export function isLongReview(body: string): boolean {
	return body.length > 220 || body.split('\n').length > 3;
}
