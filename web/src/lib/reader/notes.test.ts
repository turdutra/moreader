import { describe, expect, it } from 'vitest';
import * as web from './notes';

/** Enough of the DOM for notes.ts: there is none in these tests. */
class Fake {
	nodeType = 1;
	parentElement: Fake | null = null;
	constructor(
		readonly localName: string,
		private readonly attributes: Record<string, string>,
		readonly childNodes: (Fake | FakeText)[]
	) {
		for (const child of this.children) child.parentElement = this;
	}
	get children(): Fake[] {
		return this.childNodes.filter((c) => c instanceof Fake);
	}
	get textContent(): string {
		return this.childNodes.map((c) => (c instanceof Fake ? c.textContent : c.data)).join('');
	}
	get nextElementSibling(): Fake | null {
		const all = this.parentElement?.children ?? [];
		return all[all.indexOf(this) + 1] ?? null;
	}
	getAttribute(name: string): string | null {
		return this.attributes[name] ?? null;
	}
	find(id: string): Fake {
		const found = this.look(id);
		if (!found) throw new Error(`no #${id}`);
		return found;
	}
	private look(id: string): Fake | null {
		if (this.attributes.id === id) return this;
		for (const child of this.children) {
			const found = child.look(id);
			if (found) return found;
		}
		return null;
	}
}
class FakeText {
	nodeType = 3;
	constructor(readonly data: string) {}
}

type Child = Fake | string;
const h = (name: string, attributes: Record<string, string> = {}, ...children: Child[]) =>
	new Fake(
		name,
		attributes,
		children.map((c) => (typeof c === 'string' ? new FakeText(c) : c))
	);

// The Android reader's page has its own copy: the same cases for both.
const androidFile = '../../../../android/feature/reader/src/main/assets/reader/notes.js';
const android = (await import(
	/* @vite-ignore */ new URL(androidFile, import.meta.url).href
)) as typeof web;

describe.each([
	['web', web.noteBehind],
	['android', android.noteBehind]
])('the note behind a link (%s)', (_, noteBehind) => {
	const note = (a: Fake, target: Fake, after = true) =>
		noteBehind(a as unknown as Element, target as unknown as Element, after);
	const ref = (label = '1') => h('a', { 'epub:type': 'noteref' }, label);
	const raised = (label = '1') => h('a', {}, h('sup', {}, label));

	it('reads a footnote the page hides', () => {
		const aside = h(
			'aside',
			{ id: 'fn1', 'epub:type': 'footnote' },
			h('p', {}, 'First\n   line.'),
			h('p', {}, 'Second ', h('i', {}, 'line'), '. ', h('a', { role: 'doc-backlink' }, 'Back'))
		);
		expect(note(ref(), aside)).toEqual({ text: 'First line.\nSecond line.', hidden: true });
		// Also from a link that the book did not mark, and one that is not raised.
		expect(note(h('a', {}, 'see below'), aside)?.hidden).toBe(true);
	});

	it('never leaves a hidden footnote unread, however short or long', () => {
		const short = h('aside', { 'epub:type': 'footnote' }, '42');
		expect(note(ref(), short)?.text).toBe('42');
		const long = h('aside', { 'epub:type': 'footnote' }, 'word '.repeat(4000));
		expect(note(ref(), long)?.text.length).toBeGreaterThan(8000);
	});

	it('takes the whole marked note, also when the link points inside it', () => {
		const li = h(
			'li',
			{ role: 'doc-endnote' },
			h('p', {}, h('a', { id: 'n1' }, '1'), ' An endnote.')
		);
		expect(note(raised(), li.find('n1'))).toEqual({ text: '1 An endnote.', hidden: false });
	});

	it('knows an unmarked note by its raised or bracketed number', () => {
		const p = h('p', {}, h('a', { id: 'n3' }, '3'), '. Cf. the first edition. ', h('a', {}, '↩'));
		const at = p.find('n3');
		const expected = { text: '3. Cf. the first edition.', hidden: false };
		expect(note(raised('3'), at)).toEqual(expected);
		expect(note(h('a', {}, '[3]'), at)).toEqual(expected);
		expect(note(h('a', {}, '*'), at)).toEqual(expected);
		const sup = h('sup', {}, h('a', { id: 'r' }, '3'));
		expect(note(sup.find('r'), at)).toEqual(expected);
		// An ordinary link, or one with a plain number (a list of pages), goes there.
		expect(note(h('a', {}, 'the note'), at)).toBeNull();
		expect(note(h('a', {}, '3'), at)).toBeNull();
	});

	it('does not take a way back for a note', () => {
		const text = h('p', {}, 'Some words', h('a', { id: 'ref1' }, h('sup', {}, '1')), ' and more.');
		expect(note(raised('1'), text.find('ref1'), false)).toBeNull();
		expect(note(h('a', { role: 'doc-backlink' }, '1'), text)).toBeNull();
	});

	it('does not take a chapter for a note', () => {
		expect(note(raised('2'), h('h2', {}, 'Chapter two'))).toBeNull();
		expect(note(raised('2'), h('section', {}, h('p', {}, 'word '.repeat(400))))).toBeNull();
		expect(note(ref(), h('section', {}, h('p', {}, 'word '.repeat(4000))))).toBeNull();
	});

	it('finds the note after an empty marker (MOBI) or after its number (FB2)', () => {
		const body = h(
			'body',
			{},
			h('p', {}, 'Before.'),
			h('a', { id: 'filepos12' }),
			h('p', {}, '1. The note.'),
			h('p', {}, '2. Another.')
		);
		expect(note(raised(), body.find('filepos12'))?.text).toBe('1. The note.');
		const split = h('div', {}, h('p', { id: 'n1' }, '1'), h('p', {}, 'The note.'));
		expect(note(raised(), split.find('n1'))?.text).toBe('1\nThe note.');
		const fb2 = h(
			'section',
			{ id: 'n1' },
			h('header', {}, h('p', {}, '1')),
			h('p', {}, 'The note.')
		);
		expect(note(ref(), fb2)?.text).toBe('1\nThe note.');
	});

	it('has nothing to say about a number without words', () => {
		expect(note(raised(), h('p', {}, '1'))).toBeNull();
	});
});
