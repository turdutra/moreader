// The reader-2 components, rendered on the server side (no DOM).
import { render } from 'svelte/server';
import { describe, expect, it, vi } from 'vitest';
import { createApi } from '../api/client';
import type { ServerInfo } from '../api/info';
import type { Annotation } from '../api/reader2';
import { EMPTY_LOOKUP } from '../dictionary/lookup';
import { saveClipping } from '../journal/saved.svelte';
import { ReaderTools } from '../reader/tools.svelte';
import AnnotationsPanel from './AnnotationsPanel.svelte';
import SelectionPopup from './SelectionPopup.svelte';

vi.mock('../journal/saved.svelte', () => ({ saved: {}, saveClipping: vi.fn() }));

const nothing = () => undefined;

function tools(features: object, language = 'fi') {
	const calls: string[] = [];
	const made = new ReaderTools({
		itemId: 1,
		info: { features } as unknown as ServerInfo,
		language: () => language,
		clearSelection: nothing,
		client: createApi({
			baseUrl: 'http://test',
			fetch: (async (request: Request) => {
				calls.push(request.method);
				const body =
					request.method === 'GET'
						? []
						: { id: 'n', item_id: 1, ...(await request.json()), created_at: 1, updated_at: 1 };
				return new Response(JSON.stringify(body), {
					headers: { 'Content-Type': 'application/json' }
				});
			}) as typeof fetch
		})
	});
	return { made, calls };
}

const selected = {
	text: 'sana',
	rect: { left: 10, top: 10, width: 30, height: 10 },
	locator: { href: 'c.xhtml', text: { highlight: 'sana' } }
};

describe('the note of a highlight', () => {
	it('that could not be saved is said, and is there again when the highlight is opened', async () => {
		const { made } = tools({});
		const a = { id: 'h', kind: 'highlight', note: 'old', locator: {} } as unknown as Annotation;
		made.store.list = [a];
		made.store.update = async () => {
			made.store.error = 'Cannot reach the server.';
			return null;
		};
		await made.saveNote('h', 'typed');
		expect(made.message).toBe('Cannot reach the server.');
		expect(made.typedNote(a)).toBe('typed');
		const sent: unknown[] = [];
		made.store.update = async (_id, patch) => {
			sent.push(patch);
			return { ...a, ...patch } as Annotation;
		};
		await made.saveNote('h', 'typed');
		expect(sent).toEqual([{ note: 'typed' }]);
		expect(made.typedNote({ ...a, note: 'typed' })).toBe('typed');
		made.dispose();
	});

	it('of a deleted highlight is not sent', async () => {
		const { made, calls } = tools({});
		await made.saveNote('gone', 'typed');
		expect(calls).not.toContain('PATCH');
	});
});

describe('selection popup', () => {
	const popup = (t: ReaderTools) =>
		render(SelectionPopup, { props: { tools: t, width: 800, height: 600 } }).body;

	it('offers only copy on an older server, and asks it nothing', () => {
		const { made, calls } = tools({ send_to_ereader: false });
		made.select(selected);
		const html = popup(made);
		expect(html).toContain('Copy');
		expect(html).not.toContain('Highlight yellow');
		expect(html).not.toContain('Look up');
		expect(calls).toEqual([]);
	});

	it('offers colours, note and look up, and tells when no dictionary is built', () => {
		const { made } = tools({ translate: false });
		made.selection = selected;
		made.panel = 'lookup';
		made.lookup = {
			...EMPTY_LOOKUP,
			text: 'sana',
			source: 'fi',
			target: 'en',
			dictionary: 'no-dictionary'
		};
		const html = popup(made);
		for (const label of ['Highlight yellow', 'Highlight purple', 'Note', 'Copy', 'Look up']) {
			expect(html).toContain(label);
		}
		expect(html).toContain('No dictionary for Finnish on this server');
		expect(html).not.toContain('Translation ·');
	});

	it('shows the phrase entry and the attribution, or the translation: one at a time', () => {
		const { made } = tools({ translate: true });
		made.selection = selected;
		made.panel = 'lookup';
		made.lookup = {
			...EMPTY_LOOKUP,
			text: 'sana',
			source: 'fi',
			target: 'en',
			dictionary: 'ready',
			translation: 'ready',
			translated: '<word>',
			entries: [
				{
					word: 'sana',
					pos: 'noun',
					match: 'phrase',
					senses: [{ gloss: 'word', examples: ['yksi sana'] }],
					translations: []
				}
			]
		};
		const html = popup(made);
		expect(html).toContain('yksi sana');
		expect(html).not.toContain('&lt;word>');
		expect(html).toContain('Wiktionary');
		expect(html).toContain('CC BY-SA');
		made.panel = 'translate';
		const translated = popup(made);
		expect(translated).toContain('&lt;word>');
		expect(translated).not.toContain('yksi sana');
	});

	it('opens and asks nothing until a button is pressed, and closes at the next selection', async () => {
		const { made, calls } = tools({ translate: true });
		await new Promise((resolve) => setTimeout(resolve));
		const before = calls.length; // the annotations of the book
		made.select(selected);
		await new Promise((resolve) => setTimeout(resolve));
		expect(calls.length).toBe(before);
		let html = popup(made);
		expect(html.match(/aria-expanded="false"/g)).toHaveLength(2);
		expect(html).not.toContain('Looking up');

		made.toggle('lookup');
		expect(popup(made)).toContain('Looking up');
		made.toggle('translate');
		html = popup(made);
		expect(html).toContain('Translating');
		expect(html).not.toContain('Looking up');
		expect(html.match(/aria-expanded="true"/g)).toHaveLength(1);
		made.toggle('translate');
		expect(made.panel).toBeNull();

		made.toggle('lookup');
		// The page scrolled: the same selection again.
		made.select({ ...selected, rect: { ...selected.rect, top: 99 } });
		expect(made.panel).toBe('lookup');
		made.select({ ...selected, text: 'toinen' });
		expect(made.panel).toBeNull();
		expect(made.lookup).toEqual(EMPTY_LOOKUP);
	});

	it('has no Translate button without a translator or for a book in the user’s language', () => {
		const off = tools({ translate: false }).made;
		off.select(selected);
		expect(popup(off)).not.toContain('Translate');

		const own = tools({ translate: true }, navigator.language).made;
		own.select(selected);
		expect(popup(own)).toContain('Look up');
		expect(popup(own)).not.toContain('Translate');
	});

	it('offers Look up for up to three words, and only Translate for more', () => {
		const { made } = tools({ translate: true });
		for (const [text, lookUp] of [
			['yksi', true],
			['yksi kaksi kolme', true],
			['yksi kaksi kolme neljä', false]
		] as const) {
			made.select({ ...selected, text });
			const html = popup(made);
			expect(html.includes('Look up')).toBe(lookUp);
			expect(html).toContain('Translate');
			expect(html).not.toContain('too long');
		}
	});

	it('removes what an older version remembered about the open look-up', () => {
		const removeItem = vi.fn();
		vi.stubGlobal('localStorage', { getItem: () => 'open', setItem: nothing, removeItem });
		const { made } = tools({ translate: true });
		vi.unstubAllGlobals();
		expect(removeItem).toHaveBeenCalledWith('moreader.reader.dictionary');
		expect(made.panel).toBeNull();
	});

	it('highlights the selection with its locator', async () => {
		const { made, calls } = tools({ translate: false });
		made.selection = selected;
		await made.highlight('green', true);
		expect(calls).toContain('POST');
		expect(made.marks).toEqual([
			{ id: 'n', locator: { href: 'c.xhtml' }, color: '--highlight-green' }
		]);
		expect(made.selection).toBeNull();
		expect(made.editing).toMatchObject({ id: 'n', focusNote: true });
	});
});

describe('save as clipping', () => {
	it('keeps the selected words for the dialog, then sends them with the note', async () => {
		const { made } = tools({ translate: false });
		made.select(selected);
		made.saveAsClipping();
		// The dialog takes the focus and the selection goes.
		made.select(null);
		expect(made.clip).toEqual({
			body: { id: expect.any(String), kind: 'quote', locator: selected.locator },
			text: 'sana'
		});
		vi.mocked(saveClipping).mockImplementationOnce(async (_item, _body, onerror) => {
			onerror?.('no');
			return null;
		});
		await made.saveClip('  a word  ');
		expect(saveClipping).toHaveBeenLastCalledWith(
			1,
			{ id: made.clip!.body.id, kind: 'quote', locator: selected.locator, note: 'a word' },
			expect.any(Function)
		);
		// Refused: the dialog stays, with the reason, and nothing is lost.
		expect(made.clip).not.toBeNull();
		expect(made.clipError).toBe('no');
	});

	it('does not close or tell a newer dialog when an older answer comes late', async () => {
		const { made } = tools({ translate: false });
		made.select(selected);
		made.saveAsClipping();
		let answer: (value: unknown) => void = () => {};
		vi.mocked(saveClipping).mockImplementationOnce(
			() => new Promise((resolve) => (answer = resolve as typeof answer))
		);
		const sent = made.saveClip('old');
		made.select(selected);
		made.saveAsClipping();
		const newer = made.clip;
		answer({ id: 'first' });
		await sent;
		expect(made.clip).toBe(newer);
	});

	it('shows the dialog with the words and a note field', () => {
		const { made } = tools({ translate: false });
		made.select(selected);
		made.saveAsClipping();
		const html = render(SelectionPopup, { props: { tools: made, width: 800, height: 600 } }).body;
		expect(html).toContain('<blockquote');
		expect(html).toContain('Note (optional)');
	});
});

describe('annotation panel', () => {
	const a: Annotation = {
		id: '1',
		item_id: 1,
		kind: 'highlight',
		color: 'pink',
		note: 'why <b>',
		locator: { href: 'c', title: 'One', text: { highlight: '<i>quoted</i>' } },
		created_at: 0,
		updated_at: 0
	};
	const panel = (list: Annotation[]) =>
		render(AnnotationsPanel, {
			props: {
				list,
				exportHref: '/api/v1/works/4/annotations/export.md',
				empty: 'Nothing yet.',
				onjump: nothing,
				onupdate: nothing,
				ondelete: nothing
			}
		}).body;

	it('lists quote and note as text, with jump, delete and the export link', () => {
		const html = panel([a]);
		expect(html).toContain('href="/api/v1/works/4/annotations/export.md"');
		expect(html).toContain('&lt;i>quoted&lt;/i>');
		expect(html).toContain('why &lt;b>');
		expect(html).toContain('One');
		expect(html).toContain('Delete');
	});

	it('has no export when there is nothing', () => {
		const html = panel([]);
		expect(html).toContain('Nothing yet.');
		expect(html).not.toContain('export.md');
	});
});
