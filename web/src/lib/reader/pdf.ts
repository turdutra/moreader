// The PDF engine: the only module that imports pdfjs-dist. It shows one page at a time on a canvas.
// The worker is bundled by Vite and served from our own origin; the data files (CJK character maps,
// standard fonts, image decoders) are copied to /pdfjs/ by scripts/copy-pdfjs.mjs. No CDN (ADR 0009).
import * as pdfjs from 'pdfjs-dist';
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import type { PDFDocumentProxy, RenderTask } from 'pdfjs-dist';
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
	destroy(): Promise<void>;
}

/** A sentence for the person using the reader. */
function describe(error: unknown): Error {
	const name = (error as { name?: string } | null)?.name;
	if (name === 'PasswordException') return new Error('This PDF is password protected.');
	if (name === 'InvalidPDFException') return new Error('This file is not a valid PDF.');
	if (name === 'MissingPDFException') return new Error('This book is not on disk right now.');
	if (name === 'ResponseException' || name === 'UnexpectedResponseException') {
		return new Error('The server refused to send this PDF.');
	}
	return new Error(
		error instanceof Error && error.message ? error.message : 'Cannot open this PDF.'
	);
}

export function createPdfEngine(): PdfEngine {
	let doc: PDFDocumentProxy | null = null;
	let loading: ReturnType<typeof pdfjs.getDocument> | null = null;
	let task: RenderTask | null = null;
	let generation = 0;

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

		async destroy() {
			generation += 1;
			task?.cancel();
			task = null;
			doc = null;
			const l = loading;
			loading = null;
			await l?.destroy();
		}
	};
}
