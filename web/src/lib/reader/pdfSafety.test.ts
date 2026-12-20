import { describe, expect, it } from 'vitest';
import pdfMain from 'pdfjs-dist/build/pdf.mjs?raw';
import pdfWorker from 'pdfjs-dist/build/pdf.worker.mjs?raw';

// pdf.js used to compile some fonts and functions with `eval`/`new Function` (the
// `isEvalSupported` option; `enableScripting` is for its viewer's form scripts, which we do not
// use). pdfjs-dist 6 has neither option: there is nothing to switch off, and no dynamic code
// generation to switch off. This test fails if a later pdfjs-dist brings it back, so that the
// upgrade gets a look (and `isEvalSupported: false` in `pdf.ts`) before it ships.
const files = { 'pdf.mjs': pdfMain, 'pdf.worker.mjs': pdfWorker };

describe('pdfjs-dist', () => {
	it.each(Object.entries(files))('%s generates no code at run time', (_file, source) => {
		expect(source).not.toMatch(/\bnew Function\(/);
		expect(source).not.toMatch(/(?<![\w.$])eval\(/);
		expect(source).not.toContain('isEvalSupported');
	});
});
