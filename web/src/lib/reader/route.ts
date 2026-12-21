// Which reader opens an item (ADR 0012). Pure.

import { t } from '../i18n/index.svelte';

/**
 * - `ebook`: the foliate-js reader (EPUB, and MOBI/AZW3 and FB2, which foliate-js also renders);
 * - `pdf`: PDF.js; `comic`: the comic reader; `audio`: the player;
 * - `unsupported`: a kind this client does not know (a newer server).
 */
export type ReaderKind = 'ebook' | 'pdf' | 'comic' | 'audio' | 'unsupported';

export function readerFor(kind: string): ReaderKind {
	switch (kind) {
		case 'epub':
		case 'mobi':
		case 'fb2':
			return 'ebook';
		case 'pdf':
			return 'pdf';
		case 'comic':
			return 'comic';
		case 'audio':
			return 'audio';
		default:
			return 'unsupported';
	}
}

/** A readable name for a kind, e.g. on the work page. */
export function kindLabel(kind: string): string {
	switch (kind) {
		case 'epub':
			return 'EPUB';
		case 'pdf':
			return 'PDF';
		case 'audio':
			return t('common.audiobook');
		case 'comic':
			return t('common.comic');
		case 'mobi':
			return 'MOBI';
		case 'fb2':
			return 'FB2';
		default:
			return kind;
	}
}

/**
 * The name and MIME type the foliate-js engine gets for a book file. foliate-js decides the format
 * from the bytes for EPUB, MOBI and AZW3, but FB2 only from the file name or type, so the
 * extension of the real file matters. `path` is the file's path on the server.
 */
export function bookFileHint(kind: string, path: string): { name: string; type: string } {
	const lower = path.toLowerCase();
	if (lower.endsWith('.fb2.zip') || lower.endsWith('.fbz')) {
		return { name: 'book.fb2.zip', type: 'application/x-zip-compressed-fb2' };
	}
	if (kind === 'fb2' || lower.endsWith('.fb2')) {
		return { name: 'book.fb2', type: 'application/x-fictionbook+xml' };
	}
	if (kind === 'mobi') {
		const ext = /\.(mobi|azw3|azw|kf8)$/.exec(lower)?.[1] ?? 'mobi';
		return { name: `book.${ext}`, type: 'application/x-mobipocket-ebook' };
	}
	return { name: 'book.epub', type: 'application/epub+zip' };
}
