// The PDF engine: the only module that imports pdfjs-dist. It shows one page at a time on a canvas.
// The worker is bundled by Vite and served from our own origin; the data files (CJK character maps,
// standard fonts, image decoders) are copied to /pdfjs/ by scripts/copy-pdfjs.mjs. No CDN (ADR 0009).
import { sessionEnded } from '../api/client';
import { t } from '../i18n/index.svelte';
import * as pdfjs from 'pdfjs-dist';
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import type { PDFDocumentProxy, RenderTask } from 'pdfjs-dist';
import { findMatches, type SearchUpdate } from '../search/results';
import { fitScale, limitScaleToPixels, type FitMode } from './pdfMath';

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

/** A canvas bigger than this many pixels is rendered at a lower resolution. */
const MAX_CANVAS_PIXELS = 24_000_000;

export interface PdfInfo {
	pages: number;
	title: string;
}

export interface PdfView {
	fit: FitMode;
	/** Used when `fit` is `custom`: 1 is 100%. */
	zoom: number;
	/** The room the page may take, in CSS pixels. */
	boxWidth: number;
	boxHeight: number;
}

export interface PdfEngine {
	open(url: string): Promise<PdfInfo>;
	/** Draw a page; resolves with the scale used (so the UI can show the zoom). A newer call cancels an older one. */
	render(canvas: HTMLCanvasElement, page: number, view: PdfView): Promise<{ scale: number } | null>;
	/**
	 * Lay the page's text, transparent and selectable, into `container` over a canvas drawn at
	 * `scale`. False when a newer call took over.
	 */
	renderText(container: HTMLElement, page: number, scale: number): Promise<boolean>;
	/** The text of a page, a line break after each line. */
	pageText(page: number): Promise<string>;
	/** Search every page in order. */
	search(query: string, signal: AbortSignal): AsyncGenerator<SearchUpdate>;
	destroy(): Promise<void>;
}

/** A sentence for the person using the reader. */
export function describe(error: unknown): Error {
	const { name, message, status } = (error ?? {}) as {
		name?: string;
		message?: string;
		status?: number;
	};
	if (name === 'PasswordException') return new Error(t('web.reader.pdfPassword'));
	if (name === 'InvalidPDFException') return new Error(t('web.reader.pdfInvalid'));
	if (name === 'ResponseException') {
		if (status === 401) sessionEnded();
		if (status === 404) return new Error(t('web.reader.notOnDisk'));
		return new Error(t('web.reader.pdfRefused'));
	}
	// What the browsers say when the server is away.
	if (/fetch|network|load failed/i.test(message ?? '')) {
		return new Error(t('common.error.cannotReach'));
	}
	return new Error(message || t('web.reader.pdfFailed'));
}

export function createPdfEngine(): PdfEngine {
	let doc: PDFDocumentProxy | null = null;
	let loading: ReturnType<typeof pdfjs.getDocument> | null = null;
	let task: RenderTask | null = null;
	let generation = 0;
	let textLayer: InstanceType<typeof pdfjs.TextLayer> | null = null;
	let textGeneration = 0;

	async function pageText(pageNumber: number): Promise<string> {
		if (!doc) return '';
		const page = await doc.getPage(pageNumber);
		const content = await page.getTextContent();
		return content.items
			.map((item) => ('str' in item ? item.str + (item.hasEOL ? '\n' : '') : ''))
			.join('');
	}

	return {
		async open(url) {
			try {
				// A PDF is untrusted input. pdfjs-dist 6 has no `isEvalSupported` option (it no longer
				// generates code at run time) and we never create its scripting sandbox
				// (`enableScripting` belongs to its viewer); pdfSafety.test.ts fails if that changes.
				loading = pdfjs.getDocument({
					url,
					withCredentials: true,
					cMapUrl: '/pdfjs/cmaps/',
					cMapPacked: true,
					standardFontDataUrl: '/pdfjs/standard_fonts/',
					wasmUrl: '/pdfjs/wasm/',
					iccUrl: '/pdfjs/iccs/'
				});
				doc = await loading.promise;
			} catch (e) {
				throw describe(e);
			}
			let title = '';
			try {
				const meta = await doc.getMetadata();
				const info = meta.info as { Title?: unknown } | undefined;
				if (typeof info?.Title === 'string') title = info.Title;
			} catch {
				// no metadata: the page shows the book's own title
			}
			return { pages: doc.numPages, title };
		},

		async render(canvas, pageNumber, view) {
			if (!doc) return null;
			const mine = (generation += 1);
			task?.cancel();
			const page = await doc.getPage(pageNumber);
			if (mine !== generation) return null;
			const base = page.getViewport({ scale: 1 });
			const dpr = globalThis.devicePixelRatio || 1;
			const wanted = fitScale(
				base.width,
				base.height,
				view.boxWidth,
				view.boxHeight,
				view.fit,
				view.zoom
			);
			const drawScale = limitScaleToPixels(base.width, base.height, wanted, dpr, MAX_CANVAS_PIXELS);
			const viewport = page.getViewport({ scale: drawScale * dpr });
			canvas.width = Math.floor(viewport.width);
			canvas.height = Math.floor(viewport.height);
			canvas.style.width = `${base.width * wanted}px`;
			canvas.style.height = `${base.height * wanted}px`;
			task = page.render({ canvas, viewport });
			try {
				await task.promise;
			} catch (e) {
				if ((e as { name?: string } | null)?.name === 'RenderingCancelledException') return null;
				throw e;
			} finally {
				page.cleanup();
			}
			return mine === generation ? { scale: wanted } : null;
		},

		async renderText(container, pageNumber, scale) {
			if (!doc) return false;
			const mine = (textGeneration += 1);
			textLayer?.cancel();
			const page = await doc.getPage(pageNumber);
			if (mine !== textGeneration) return false;
			container.replaceChildren();
			// What pdf.js's own style sheet computes from the zoom.
			container.style.setProperty('--total-scale-factor', String(scale * (page.userUnit || 1)));
			container.style.setProperty('--scale-round-x', '1px');
			container.style.setProperty('--scale-round-y', '1px');
			const layer = new pdfjs.TextLayer({
				textContentSource: page.streamTextContent(),
				container,
				viewport: page.getViewport({ scale })
			});
			textLayer = layer;
			try {
				await layer.render();
			} catch (e) {
				if (mine !== textGeneration) return false;
				throw e;
			}
			return mine === textGeneration;
		},

		pageText,

		async *search(query, signal) {
			const pages = doc?.numPages ?? 0;
			for (let n = 1; n <= pages; n += 1) {
				if (signal.aborted) return;
				const text = await pageText(n);
				if (signal.aborted) return;
				yield { hits: findMatches(text, query, n), progress: n / pages };
			}
		},

		async destroy() {
			generation += 1;
			textGeneration += 1;
			textLayer?.cancel();
			textLayer = null;
			// The canvas it keeps in <body> to measure text.
			pdfjs.TextLayer.cleanup();
			task?.cancel();
			task = null;
			doc = null;
			const l = loading;
			loading = null;
			await l?.destroy();
		}
	};
}
