// Not part of foliate-js: our hand-written types for the part of `overlayer.js` that
// src/lib/reader/epub.ts uses (see view.d.ts).

export type Draw = (rects: DOMRectList, options?: { color?: string }) => SVGElement;

export class Overlayer {
	add(key: string, range: Range, draw: Draw, options?: { color?: string }): void;
	remove(key: string): void;
	/** The drawing under a point of the chapter's frame, newest first; empty when there is none. */
	hitTest(point: { x: number; y: number }): [string, Range] | [];
	static highlight: Draw;
	static outline: Draw;
}
