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
import {
	MAX_HIGHLIGHT_BYTES,
	byteLength,
	colorToken,
	highlightColor,
	textOf
} from '../annotations/list';
import { AnnotationStore } from '../annotations/store.svelte';
import { updateClipping, type CreateClipping } from '../api/journal';
import { errorMessage } from '../format';
import { saveClipping } from '../journal/saved.svelte';
import { baseLanguage, loadTargetLanguage, safeStorage } from '../dictionary/language';
import { EMPTY_LOOKUP, createLookup, type LookupState } from '../dictionary/lookup';
import { copyText } from './clipboard';
import { parseLocator, type Locator } from './locator';
import type { Box } from './popover';

export interface Selected {
	text: string;
	rect: Box;
	locator: Locator;
}

const DICTIONARY_KEY = 'moreader.reader.dictionary';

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
	/** Is the dictionary part of the popup unfolded? Remembered. */
	dictionaryOpen = $state(true);
	/** A short message for the reader: "Copied.", or why something did not work. */
	message = $state<string | null>(null);
	/** The quote whose note is being asked for (ADR 0023): captured at the press of the button. */
	clip = $state.raw<{ body: CreateClipping; text: string } | null>(null);
	clipError = $state<string | null>(null);
	clipBusy = $state(false);
	private busy = false;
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
			this.dictionaryOpen = safeStorage()?.getItem(DICTIONARY_KEY) !== 'closed';
		} catch {
			// storage refused: unfolded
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
		this.selection = selected;
		if (selected) {
			this.editing = null;
			this.message = null;
			this.ask(selected.text);
		} else if (!this.editing) {
			this.lookups.clear();
		}
	}

	private ask(text: string): void {
		if (!this.dictionaryOpen) return this.lookups.clear();
		this.lookups.select(
			text,
			baseLanguage(this.options.language()) ?? 'en',
			loadTargetLanguage(safeStorage(), navigator.languages)
		);
	}

	toggleDictionary(): void {
		this.dictionaryOpen = !this.dictionaryOpen;
		try {
			safeStorage()?.setItem(DICTIONARY_KEY, this.dictionaryOpen ? 'open' : 'closed');
		} catch {
			// not remembered
		}
		if (this.selection) this.ask(this.selection.text);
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
		this.lookups.clear();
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
					body: { kind: 'quote', locator: selected.locator as unknown as Record<string, never> },
					text: selected.text
				}
			: {
					body: { kind: 'quote', source_highlight_id: edited!.id },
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
			(message) => (this.clipError = message)
		);
		// A highlight saved before gives its first clipping back: add the note to that one.
		if (made && typed && made.note !== typed) {
			try {
				const both = [made.note, typed].filter(Boolean).join('\n');
				await updateClipping(made.id, { note: both }, this.options.client);
			} catch (e) {
				this.clipError = errorMessage(e);
				this.clipBusy = false;
				return;
			}
		}
		this.clipBusy = false;
		if (!made) return;
		this.clip = null;
		this.close();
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
