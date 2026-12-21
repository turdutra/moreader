// The reader-2 components, rendered on the server side (no DOM).
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import { createApi } from '../api/client';
import type { ServerInfo } from '../api/info';
import type { Annotation } from '../api/reader2';
import { EMPTY_LOOKUP } from '../dictionary/lookup';
import { ReaderTools } from '../reader/tools.svelte';
import AnnotationsPanel from './AnnotationsPanel.svelte';
import SelectionPopup from './SelectionPopup.svelte';

const nothing = () => undefined;

function tools(features: object) {
	const calls: string[] = [];
	const made = new ReaderTools({
		itemId: 1,
		info: { features } as unknown as ServerInfo,
		language: () => 'fi',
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

	it('shows the phrase entry, the translation and the attribution', () => {
		const { made } = tools({ translate: true });
		made.selection = selected;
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
		expect(html).toContain('&lt;word>');
		expect(html).toContain('Wiktionary');
		expect(html).toContain('CC BY-SA');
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
