// What the player keeps in this browser (ADR 0039, slice 1): the speed of each book, its two
// switches and "Where I was". Storage can be missing, full or refused: then nothing is remembered.

/** Books whose speed, and whose marks, are kept: the newest ones. */
export const KEPT_BOOKS = 200;
/** Marks kept per book. */
export const KEPT_MARKS = 100;
/** Two marks closer than this are one. */
export const SAME_S = 5;

const SPEEDS_KEY = 'moreader.player.speeds';
/** The single speed of before speeds belonged to books: the first "last speed". */
const OLD_RATE_KEY = 'moreader.player.rate';
const MARKS_KEY = 'moreader.player.marks';
const REWIND_KEY = 'moreader.player.rewind';
const CHAPTER_KEYS_KEY = 'moreader.player.chapterKeys';

/** A pause or a jump: where the listener was. */
export interface PlayMark {
	kind: 'jump' | 'pause';
	position_s: number;
	/** When, milliseconds. */
	at: number;
	/** Seconds the sleep timer had already gone back when this pause began. */
	back_s: number;
}

function read(key: string): string | null {
	try {
		return localStorage.getItem(key);
	} catch {
		return null;
	}
}

function write(key: string, value: string | null): void {
	try {
		if (value === null) localStorage.removeItem(key);
		else localStorage.setItem(key, value);
	} catch {
		// ignore: it is forgotten
	}
}

function parse(text: string | null): unknown {
	try {
		return JSON.parse(text ?? 'null');
	} catch {
		return null;
	}
}

// ---- speeds ----

interface Speeds {
	last: number | null;
	/** [item id, speed], the most recently used at the end. */
	books: [number, number][];
}

function loadSpeeds(): Speeds {
	const raw = parse(read(SPEEDS_KEY)) as Partial<Speeds> | null;
	const old = Number(read(OLD_RATE_KEY));
	return {
		last: typeof raw?.last === 'number' ? raw.last : old > 0 ? old : null,
		books: Array.isArray(raw?.books) ? raw.books.filter(Array.isArray) : []
	};
}

/** `books` with `itemId` at `speed`, newest last, no more than `KEPT_BOOKS`. */
function withBook(speeds: Speeds, itemId: number, speed: number): [number, number][] {
	const rest = speeds.books.filter(([id]) => id !== itemId);
	return [...rest, [itemId, speed] as [number, number]].slice(-KEPT_BOOKS);
}

/** The speed of a book; a new one takes the last speed chosen, and keeps it. */
export function speedFor(itemId: number, allowed: readonly number[]): number {
	const speeds = loadSpeeds();
	const own = speeds.books.find(([id]) => id === itemId)?.[1];
	const speed = [own, speeds.last, 1].find((s) => typeof s === 'number' && allowed.includes(s))!;
	const last = speeds.last ?? speed;
	write(SPEEDS_KEY, JSON.stringify({ last, books: withBook(speeds, itemId, speed!) }));
	return speed!;
}

/** The listener chose a speed: the book's, and the one the next new book starts with. */
export function chooseSpeed(itemId: number | null, speed: number): void {
	const speeds = loadSpeeds();
	const books = itemId === null ? speeds.books : withBook(speeds, itemId, speed);
	write(SPEEDS_KEY, JSON.stringify({ last: speed, books }));
}

// ---- the two switches ----

/** Going back a little after a pause: on until switched off. */
export const loadRewindAfterPause = (): boolean => read(REWIND_KEY) !== 'off';
export const storeRewindAfterPause = (on: boolean): void => write(REWIND_KEY, on ? null : 'off');

/** "Next" and "previous" of a headset or keyboard change chapter: off until switched on. */
export const loadChapterKeys = (): boolean => read(CHAPTER_KEYS_KEY) === 'on';
export const storeChapterKeys = (on: boolean): void => write(CHAPTER_KEYS_KEY, on ? 'on' : null);

// ---- "Where I was" ----

/** `marks` (newest first) with `mark` on top, which replaces the ones next to it. */
export function addToMarks(marks: PlayMark[], mark: PlayMark): PlayMark[] {
	let same = 0;
	while (same < marks.length && Math.abs(marks[same].position_s - mark.position_s) < SAME_S) {
		same += 1;
	}
	return [mark, ...marks.slice(same)].slice(0, KEPT_MARKS);
}

/** [item id, marks newest first], the book most recently marked at the end. */
type AllMarks = [number, PlayMark[]][];

function loadAll(): AllMarks {
	const raw = parse(read(MARKS_KEY));
	return Array.isArray(raw) ? (raw.filter(Array.isArray) as AllMarks) : [];
}

export function loadMarks(itemId: number): PlayMark[] {
	return loadAll().find(([id]) => id === itemId)?.[1] ?? [];
}

/** Add a mark to a book and return its marks. */
export function addMark(itemId: number, mark: PlayMark): PlayMark[] {
	const all = loadAll();
	const marks = addToMarks(all.find(([id]) => id === itemId)?.[1] ?? [], mark);
	const rest = all.filter(([id]) => id !== itemId);
	write(
		MARKS_KEY,
		JSON.stringify([...rest, [itemId, marks] as [number, PlayMark[]]].slice(-KEPT_BOOKS))
	);
	return marks;
}

/** At sign-out: where somebody listened is theirs. */
export function clearMarks(): void {
	write(MARKS_KEY, null);
}
