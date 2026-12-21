// Pages of PDFs as images, for the clippings wall (the server only serves pages of comics). One
// page is drawn at a time, with the same pdf.js engine the reader uses, loaded only when needed.
import { listItemFiles, fileContentUrl } from '../api/works';
import type { PdfEngine } from '../reader/pdf';

const ZOOM = 1.4;
const MAX_IMAGES = 40;
const MAX_DOCUMENTS = 2;

const images = new Map<string, Promise<string>>();
const documents = new Map<number, Promise<PdfEngine>>();
let queue: Promise<unknown> = Promise.resolve();

async function open(itemId: number): Promise<PdfEngine> {
	const known = documents.get(itemId);
	if (known) return known;
	const made = (async () => {
		const { createPdfEngine } = await import('../reader/pdf');
		const file = (await listItemFiles(itemId)).find((f) => !f.missing);
		if (!file) throw new Error('missing');
		const engine = createPdfEngine();
		await engine.open(fileContentUrl(file.id));
		return engine;
	})();
	documents.set(itemId, made);
	made.catch(() => documents.delete(itemId));
	for (const [id, old] of documents) {
		if (documents.size <= MAX_DOCUMENTS) break;
		documents.delete(id);
		void old.then((e) => e.destroy()).catch(() => {});
	}
	return made;
}

async function draw(itemId: number, page: number): Promise<string> {
	const engine = await open(itemId);
	const canvas = document.createElement('canvas');
	const done = await engine.render(canvas, page + 1, {
		fit: 'custom',
		zoom: ZOOM,
		boxWidth: 0,
		boxHeight: 0
	});
	if (!done) throw new Error('cancelled');
	return canvas.toDataURL('image/jpeg', 0.85);
}

/** Page `page` (0 is the first) of the PDF of an item, as a data: URL. */
export function pdfPageImage(itemId: number, page: number): Promise<string> {
	const key = `${itemId}:${page}`;
	const known = images.get(key);
	if (known) return known;
	const made = queue.then(() => draw(itemId, page));
	queue = made.catch(() => {});
	images.set(key, made);
	made.catch(() => images.delete(key));
	const oldest = images.keys().next().value;
	if (images.size > MAX_IMAGES && oldest !== undefined) images.delete(oldest);
	return made;
}
