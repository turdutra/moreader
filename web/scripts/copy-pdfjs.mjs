// Copies the data files PDF.js loads at run time (CJK character maps, the standard 14 fonts, the
// JPEG 2000 / JBIG2 decoders, ICC profiles) from node_modules into static/pdfjs/, which SvelteKit
// serves from /pdfjs/. They come from our own server, never from a CDN (ADR 0009). The folder is
// git-ignored; `npm run dev` and `npm run build` run this first. The worker itself is bundled by
// Vite (see src/lib/reader/pdf.ts).
import { cpSync, existsSync, mkdirSync, rmSync } from 'node:fs';

const from = new URL('../node_modules/pdfjs-dist/', import.meta.url);
const to = new URL('../static/pdfjs/', import.meta.url);

if (!existsSync(from)) {
	console.error('pdfjs-dist is not installed: run `npm ci` first');
	process.exit(1);
}
rmSync(to, { recursive: true, force: true });
mkdirSync(to, { recursive: true });
for (const dir of ['cmaps', 'standard_fonts', 'wasm', 'iccs']) {
	cpSync(new URL(`${dir}/`, from), new URL(`${dir}/`, to), { recursive: true });
}
console.log('pdfjs data files copied to static/pdfjs/');
