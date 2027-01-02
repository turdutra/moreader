import { describe as group, expect, it, vi } from 'vitest';

vi.mock('pdfjs-dist', () => ({ GlobalWorkerOptions: {} }));
vi.mock('pdfjs-dist/build/pdf.worker.min.mjs?url', () => ({ default: 'worker.js' }));

const { describe } = await import('./pdf');
const { setUnauthorizedHandler } = await import('../api/client');

const why = (name: string, message = 'x', status?: number) =>
	describe(Object.assign(new Error(message), { name, status })).message;

group('what is said when a PDF does not open', () => {
	it('has words for every reason', () => {
		expect(why('InvalidPDFException')).toBe('This file is not a valid PDF.');
		expect(why('ResponseException', 'x', 404)).toBe('This book is not on disk right now.');
		expect(why('ResponseException', 'x', 500)).toBe('The server refused to send this PDF.');
		// Chromium, Firefox and Safari without a connection.
		for (const message of [
			'Failed to fetch',
			'NetworkError when attempting to fetch resource.',
			'Load failed'
		]) {
			expect(why('UnknownErrorException', message)).toBe('Cannot reach the server.');
		}
		expect(why('FormatError', '')).not.toBe('');
	});

	it('ends the session when the server says that there is none', () => {
		const ended = vi.fn();
		setUnauthorizedHandler(ended);
		why('ResponseException', 'x', 401);
		expect(ended).toHaveBeenCalledOnce();
		setUnauthorizedHandler(null);
	});
});
