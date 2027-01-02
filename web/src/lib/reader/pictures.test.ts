import { describe, expect, it } from 'vitest';
import { pictureAt, tapOpensPicture } from './pictures';

interface Fake {
	name: string;
	attrs?: Record<string, string>;
	size?: [number, number];
	/** What `closest` finds, by selector. */
	closest?: Record<string, unknown>;
	query?: Record<string, unknown>;
	all?: Record<string, unknown[]>;
	src?: string;
	text?: string;
}

function el(f: Fake): Element {
	const [width, height] = f.size ?? [300, 200];
	return {
		localName: f.name,
		src: f.src,
		currentSrc: f.src,
		textContent: f.text ?? '',
		getAttribute: (n: string) => f.attrs?.[n] ?? null,
		getAttributeNS: (_: string, n: string) => f.attrs?.[`xlink:${n}`] ?? null,
		getBoundingClientRect: () => ({ width, height }),
		closest: (s: string) => f.closest?.[s] ?? null,
		querySelector: (s: string) => f.query?.[s] ?? null,
		querySelectorAll: (s: string) => f.all?.[s] ?? []
	} as unknown as Element;
}

const LINK = 'a[href], a[*|href]';

describe('pictureAt', () => {
	it('opens an image with its text', () => {
		const img = el({ name: 'img', src: 'blob:x', attrs: { alt: 'A map' } });
		expect(pictureAt(img)).toMatchObject({ src: 'blob:x', alt: 'A map' });
	});

	it('leaves links and decoration alone', () => {
		expect(pictureAt(el({ name: 'img', src: 'blob:x', closest: { [LINK]: {} } }))).toBeNull();
		expect(pictureAt(el({ name: 'img', src: 'blob:x', size: [47, 200] }))).toBeNull();
		expect(pictureAt(el({ name: 'img', src: 'blob:x', size: [200, 20] }))).toBeNull();
		expect(pictureAt(el({ name: 'p' }))).toBeNull();
		expect(pictureAt(null)).toBeNull();
	});

	it('takes the figure’s caption when the image says nothing', () => {
		const caption = el({ name: 'figcaption', text: ' The  harbour ' });
		const figure = el({ name: 'figure', query: { figcaption: caption } });
		const img = el({ name: 'img', src: 'blob:x', closest: { figure } });
		expect(pictureAt(img)?.alt).toBe('The harbour');
	});

	it('opens the image inside an SVG cover', () => {
		const image = el({ name: 'image', attrs: { 'xlink:href': 'blob:cover' } });
		const svg = el({
			name: 'svg',
			all: { image: [image] },
			query: { title: el({ name: 'title', text: 'Cover' }) }
		});
		const target = el({ name: 'image', closest: { svg } });
		expect(pictureAt(target)).toMatchObject({ src: 'blob:cover', alt: 'Cover', element: svg });
	});
});

describe('tapOpensPicture', () => {
	it('lets the sides of a page-wide picture turn the page', () => {
		expect(tapOpensPicture('toggle-chrome', { width: 400 }, 400)).toBe(true);
		expect(tapOpensPicture('next', { width: 400 }, 400)).toBe(false);
		expect(tapOpensPicture('next', { width: 120 }, 400)).toBe(true);
	});
});
