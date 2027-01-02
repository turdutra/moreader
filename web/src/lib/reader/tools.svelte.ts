// What the ebook and PDF readers share around the text: the annotations of the item, the current
// selection with its dictionary entries, the highlight being edited, and the bookmark button.
import { t } from '../i18n/index.svelte';
import { api, type Api } from '../api/client';
import type { ServerInfo } from '../api/info';
import {
	listDictionaries,
	lookupWords,
	reader2Supported,
	translateEnabled,
	translateText,
	type Annotation,
	type HighlightColor
} from '../api/reader2';
import { saveWord } from '../api/words';
import { account } from '../account.svelte';
import {
	MAX_HIGHLIGHT_BYTES,
	byteLength,
	colorToken,
	highlightColor,
	textOf
} from '../annotations/list';
import { AnnotationStore } from '../annotations/store.svelte';
import type { CreateClipping } from '../api/journal';
import { clippingId } from '../journal/dialogs';
import { saved, saveClipping } from '../journal/saved.svelte';
import { baseLanguage, loadTargetLanguage, safeStorage } from '../dictionary/language';
import {
	EMPTY_LOOKUP,
	canDefine,
	createLookup,
	lookupText,
	type LookupState
} from '../dictionary/lookup';
import { copyText } from './clipboard';
import { parseLocator, type Locator } from './locator';
import { chapterLanguage } from './language';
import { sentenceAround } from './sentence';
import type { Box } from './popover';

export interface Selected {
	text: string;
	rect: Box;
	locator: Locator;
	/** The sentence around the words, when the reader can tell. */
	sentence?: string;
}

/** Where older versions remembered that the look-up was open; it is not remembered any more. */
const OLD_DICTIONARY_KEY = 'moreader.reader.dictionary';

export interface ReaderToolsOptions {
	itemId: number;
	info: ServerInfo | null;
	/** The book's language tag, if it says one. */
	language: () => string | null;
	/** Drop the selection in the book. */
	clearSelection: () => void;
	client?: Api;
}

export class ReaderTools {
	/** Annotations and dictionaries exist on this server. */
	readonly enabled: boolean;
	readonly store: AnnotationStore;
	selection = $state.raw<Selected | null>(null);
	/** The highlight whose editor is open. */
	editing = $state.raw<{ id: string; rect: Box; focusNote: boolean } | null>(null);
	lookup = $state.raw<LookupState>(EMPTY_LOOKUP);
	/** Which of "Look up" and "Translate" is open under the buttons; a new selection has none. */
	panel = $state<'lookup' | 'translate' | null>(null);
	/** A short message for the reader: "Copied.", or why something did not work. */
	message = $state<string | null>(null);
	/** The quote whose note is being asked for (ADR 0023): captured at the press of the button. */
	clip = $state.raw<{ body: CreateClipping; text: string } | null>(null);
	clipError = $state<string | null>(null);
	clipBusy = $state(false);
	private busy = false;
	/** Notes that could not be saved, by highlight: still there when it is opened again. */
	private unsaved: Record<string, string> = {};
	/** The selection whose word was kept, so that closing and opening counts once. */
	private kept: string | null = null;
	private messageTimer: ReturnType<typeof setTimeout> | undefined;
	private readonly lookups: ReturnType<typeof createLookup>;

	constructor(private readonly options: ReaderToolsOptions) {
		const client = options.client ?? api;
		this.enabled = reader2Supported(options.info);
		this.store = new AnnotationStore(options.itemId, client);
		if (this.enabled) void this.store.load();
		this.lookups = createLookup({
			supported: this.enabled,
			translate: translateEnabled(options.info),
			dictionaries: () => listDictionaries(client),
			lookup: (lang, q, target) => lookupWords(lang, q, target, client),
			translateText: (body) => translateText(body, client),
			onChange: (state) => (this.lookup = state)
		});
		try {
			safeStorage()?.removeItem(OLD_DICTIONARY_KEY);
		} catch {
			// storage refused: it stays, unread
		}
	}

	/** Highlights as the engines draw them. */
	get marks() {
		return this.store.list.flatMap((a) => {
			const locator = a.kind === 'highlight' ? parseLocator(a.locator) : null;
			return locator ? [{ id: a.id, locator, color: colorToken(a.color) }] : [];
		});
	}

	get bookmarks(): Annotation[] {
		return this.store.list.filter((a) => a.kind === 'bookmark');
	}

	get edited(): Annotation | null {
		const id = this.editing?.id;
		return this.store.list.find((a) => a.id === id) ?? null;
	}

	get open(): boolean {
		return this.selection !== null || this.editing !== null;
	}

	select(selected: Selected | null): void {
		// The readers report a selection again when the page scrolls: that is not a new one.
		const same =
			selected !== null &&
			this.selection !== null &&
			selected.text === this.selection.text &&
			JSON.stringify(selected.locator) === JSON.stringify(this.selection.locator);
		this.selection = selected;
		if (selected) {
			this.editing = null;
			this.message = null;
			if (!same) this.forget();
		} else if (!this.editing) {
			this.forget();
		}
	}

	private forget(): void {
		this.panel = null;
		this.lookups.clear();
	}

	private languages(): { source: string; target: string } {
		return {
			source: baseLanguage(this.options.language()) ?? 'en',
			target: loadTargetLanguage(safeStorage(), navigator.languages)
		};
	}

	/** The selection is a word or a short expression. */
	get canLookUp(): boolean {
		return this.enabled && canDefine(this.selection?.text ?? '', this.languages().source);
	}

	/** A translator, and a book that is not in the user's language already. */
	get canTranslate(): boolean {
		if (!this.enabled || !translateEnabled(this.options.info)) return false;
		if (lookupText(this.selection?.text ?? '') === '') return false;
		// A book that does not say its language may be in any: the translator finds out.
		if (baseLanguage(this.options.language()) === null) return true;
		const { source, target } = this.languages();
		return source !== target;
	}

	/** "Look up" or "Translate": open it, asking the server only now, or close it. */
	toggle(panel: 'lookup' | 'translate'): void {
		const selected = this.selection;
		if (!selected) return;
		this.panel = this.panel === panel ? null : panel;
		if (!this.panel) return;
		const { source, target } = this.languages();
		if (panel === 'lookup') {
			this.lookups.ask('dictionary', selected.text, source, target);
			this.keepWord(selected, source);
		} else {
			const known = baseLanguage(this.options.language()) !== null;
			this.lookups.ask('translation', selected.text, known ? source : 'auto', target);
		}
	}

	/** Put the looked-up word on the account's list (ADR 0039). Nobody waits, nothing is said. */
	private keepWord(selected: Selected, source: string): void {
		const features = this.options.info?.features as { words?: boolean } | undefined;
		if (!features?.words || account.settings?.keep_words === false) return;
		const word = lookupText(selected.text);
		const key = `${word}\n${JSON.stringify(selected.locator)}`;
		if (!word || this.kept === key) return;
		this.kept = key;
		const language =
			chapterLanguage(this.options.language()?.replaceAll('_', '-'), null, []) ?? source;
		const context = selected.locator.text;
		const sentence =
			selected.sentence ??
			sentenceAround(context?.before ?? '', selected.text, context?.after ?? '', language);
		void saveWord(
			{
				word,
				language,
				sentence,
				item_id: this.options.itemId,
				locator: selected.locator as unknown as Record<string, never>
			},
			this.options.client ?? api
		).catch(() => {});
	}

	openMark(id: string, rect: Box): void {
		this.close();
		this.editing = { id, rect, focusNote: false };
	}

	/** Close the popup; says whether there was one. */
	close(): boolean {
		const was = this.open;
		if (this.selection) this.options.clearSelection();
		this.selection = null;
		this.editing = null;
		this.message = null;
		this.forget();
		return was;
	}

	/** Highlight the selection; `withNote` then opens its editor. */
	async highlight(color: HighlightColor, withNote = false): Promise<void> {
		const selected = this.selection;
		if (!selected || this.busy) return;
		if (byteLength(selected.locator.text?.highlight ?? selected.text) > MAX_HIGHLIGHT_BYTES) {
			this.message = t('web.reader.tooMuchText');
			return;
		}
		this.busy = true;
		const made = await this.store.add({ kind: 'highlight', locator: selected.locator, color });
		this.busy = false;
		if (!made) {
			this.message = this.store.error;
			return;
		}
		// Something else was selected while the server answered: leave that popup alone.
		if (this.selection && this.selection.text !== selected.text) return;
		this.close();
		if (withNote) this.editing = { id: made.id, rect: selected.rect, focusNote: true };
	}

	/**
	 * "Save as clipping" (ADR 0023): the selection, or a copy of the highlight being edited. It is
	 * taken now, before the dialog for the note takes the focus and the selection goes.
	 */
	saveAsClipping(): void {
		const selected = this.selection;
		const edited = this.edited;
		if (!selected && !edited) return;
		if (
			selected &&
			byteLength(selected.locator.text?.highlight ?? selected.text) > MAX_HIGHLIGHT_BYTES
		) {
			this.message = t('web.reader.tooMuchText');
			return;
		}
		this.clipError = null;
		this.clip = selected
			? {
					body: {
						id: clippingId(),
						kind: 'quote',
						locator: selected.locator as unknown as Record<string, never>
					},
					text: selected.text
				}
			: {
					body: { id: clippingId(), kind: 'quote', source_highlight_id: edited!.id },
					text: textOf(edited!).highlight ?? ''
				};
	}

	/** Save the captured quote; the dialog stays, with the reason, when it is refused. */
	async saveClip(note: string): Promise<void> {
		const clip = this.clip;
		if (this.clipBusy || !clip) return;
		this.clipBusy = true;
		this.clipError = null;
		const typed = note.trim();
		const made = await saveClipping(
			this.options.itemId,
			{ ...clip.body, ...(typed ? { note: typed } : {}) },
			(message) => {
				// The dialog is gone (the reader was left): the toast says it.
				if (this.clip === clip) this.clipError = message;
				else saved.error = message;
			}
		);
		this.clipBusy = false;
		if (!made || this.clip !== clip) return;
		this.clip = null;
		this.close();
	}

	/** What the note's field starts with. */
	typedNote(a: Annotation): string {
		return this.unsaved[a.id] ?? a.note ?? '';
	}

	/** Save the note of a highlight, and say so when that does not work. */
	async saveNote(id: string, typed: string): Promise<void> {
		const note = typed.trim();
		const a = this.store.list.find((x) => x.id === id);
		// Deleted, or nothing new.
		const done =
			!a ||
			note === (a.note ?? '') ||
			(await this.store.update(id, { note: note === '' ? null : note })) !== null;
		if (done) delete this.unsaved[id];
		else {
			this.unsaved[id] = typed;
			this.say(this.store.error ?? '');
		}
	}

	async recolor(color: HighlightColor): Promise<void> {
		const a = this.edited;
		if (a && highlightColor(a.color) !== color) await this.store.update(a.id, { color });
	}

	async removeEdited(): Promise<void> {
		const a = this.edited;
		if (a && (await this.store.remove(a.id))) this.editing = null;
	}

	async copy(): Promise<void> {
		const edited = this.edited;
		const text = this.selection?.text ?? (edited ? textOf(edited).highlight : undefined);
		if (!text) return;
		this.say((await copyText(text)) ? t('web.reader.copied') : t('web.reader.copyRefused'));
	}

	say(message: string): void {
		this.message = message;
		clearTimeout(this.messageTimer);
		this.messageTimer = setTimeout(() => (this.message = null), 3000);
	}

	/** Remove the bookmarks on the page, or add one where `locator` says. */
	async toggleBookmark(onPage: Annotation[], locator: () => Locator | null): Promise<void> {
		if (this.busy) return;
		this.busy = true;
		if (onPage.length > 0) {
			for (const a of onPage) await this.store.remove(a.id);
		} else {
			const place = locator();
			if (place) await this.store.add({ kind: 'bookmark', locator: place });
		}
		this.busy = false;
		if (this.store.error) this.say(this.store.error);
	}

	dispose(): void {
		clearTimeout(this.messageTimer);
		this.lookups.clear();
	}
}
