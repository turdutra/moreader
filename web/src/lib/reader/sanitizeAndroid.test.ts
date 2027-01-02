import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// The page of the Android reader for MOBI, AZW3 and FB2 cleans its books itself, by the same rules
// (`SanitizerParityTest` in the app holds the lists together). Here, because the app's tests run no
// modules of the page.
const file = '../../../../android/feature/reader/src/main/assets/reader/sanitize.js';
const { cleanBook, isForbiddenElement, markupType, stripActiveAttributes } = await import(
	/* @vite-ignore */ new URL(file, import.meta.url).href
);

function el(localName: string, attributes: Record<string, string> = {}) {
	const map = new Map(Object.entries(attributes));
	return {
		localName,
		removed: false,
		get attributes() {
			return Array.from(map, ([name, value]) => ({ name, value }));
		},
		getAttribute: (name: string) => map.get(name) ?? null,
		removeAttribute: (name: string) => void map.delete(name),
		has: (name: string) => map.has(name),
		remove() {
			this.removed = true;
		}
	};
}

beforeEach(() => {
	// Enough of a DOM: what was parsed as, and that the cleaned document is what is written.
	vi.stubGlobal(
		'DOMParser',
		class {
			parseFromString(source: string, type: string) {
				const script = el('script');
				return {
					querySelector: () => null,
					querySelectorAll: () => [script],
					written: () => `${type}:${source}:${script.removed ? 'clean' : 'UNSAFE'}`
				};
			}
		}
	);
	vi.stubGlobal(
		'XMLSerializer',
		class {
			serializeToString(doc: { written: () => string }) {
				return doc.written();
			}
		}
	);
});
afterEach(() => vi.unstubAllGlobals());

describe('the cleaning of the Android reader', () => {
	it('cleans the chapters of a MOBI and an AZW3, which pass through the serializer only', () => {
		const script = el('script');
		const write = (doc: unknown) => (doc && script.removed ? 'clean' : 'UNSAFE');
		const mobi = {
			sections: [{ id: 0 }],
			serializer: { serializeToString: write },
			transformTarget: new EventTarget()
		};
		cleanBook(mobi);
		expect(mobi.serializer.serializeToString({ querySelectorAll: () => [script] })).toBe('clean');
	});

	it('cleans what the search and the notes read', async () => {
		const script = el('script');
		const fb2 = {
			sections: [{ id: 0, createDocument: () => ({ querySelectorAll: () => [script] }) }]
		};
		cleanBook(fb2);
		await fb2.sections[0].createDocument();
		expect(script.removed).toBe(true);
	});

	async function passed(type: string, name: string | undefined, data: unknown) {
		const book = { sections: [{ id: 'b.foo' }], transformTarget: new EventTarget() };
		cleanBook(book);
		const detail = { type, name, data };
		book.transformTarget.dispatchEvent(new CustomEvent('data', { detail }));
		return { type: detail.type, data: await detail.data };
	}

	it('cleans markup however its type is written, and a page whatever its type', async () => {
		expect(await passed('Text/XML; charset=utf-8', undefined, new Blob(['x']))).toEqual({
			type: 'text/xml',
			data: 'text/xml:x:clean'
		});
		expect(await passed('foo/bar', 'b.foo', 'x')).toEqual({
			type: 'text/html',
			data: 'text/html:x:clean'
		});
		expect(await passed('text/css', undefined, 'p{}')).toEqual({ type: 'text/css', data: 'p{}' });
	});

	it('refuses script files', () => {
		const book = { sections: [], transformTarget: new EventTarget() };
		cleanBook(book);
		const detail = { type: 'text/javascript', isScript: true, allow: true };
		book.transformTarget.dispatchEvent(new CustomEvent('load', { detail }));
		expect(detail.allow).toBe(false);
	});

	it('goes by what stands behind the prefix of a link', () => {
		const a = el('a', { 'k:href': 'java\nscript:alert(1)' });
		stripActiveAttributes(a);
		expect(a.has('k:href')).toBe(false);
		expect(isForbiddenElement(el('use', { href: '#i', 'k:href': 'https://x.example/a' }))).toBe(
			true
		);
		expect(isForbiddenElement(el('use', { 'k:href': '#i' }))).toBe(false);
		expect(markupType('image/png')).toBe(null);
	});
});
