// The PDF pages of the clippings wall: documents and pictures are let go when the wall closes.
import { describe, expect, it, vi } from 'vitest';
import type * as WorksApi from '../api/works';

const engine = vi.hoisted(() => ({
	open: vi.fn(async () => ({ pages: 3, title: '' })),
	render: vi.fn(async () => ({ scale: 1 })),
	destroy: vi.fn(async () => {})
}));
vi.mock('../reader/pdf', () => ({ createPdfEngine: () => engine }));
vi.mock('../api/works', async (original) => ({
	...(await original<typeof WorksApi>()),
	listItemFiles: async () => [{ id: 1, missing: false }]
}));
vi.stubGlobal('document', {
	createElement: () => ({ toDataURL: () => 'data:image/jpeg;base64,x' })
});

import { pdfPageImage, releasePdfPages } from './pdfPage';

describe('PDF page pictures', () => {
	it('are drawn once, and released with their documents', async () => {
		expect(await pdfPageImage(7, 0)).toContain('data:image/jpeg');
		await pdfPageImage(7, 0);
		expect(engine.render).toHaveBeenCalledTimes(1);
		releasePdfPages();
		await vi.waitFor(() => expect(engine.destroy).toHaveBeenCalledTimes(1));
		// Asked again, it is drawn again.
		await pdfPageImage(7, 0);
		expect(engine.render).toHaveBeenCalledTimes(2);
		expect(engine.open).toHaveBeenCalledTimes(2);
	});

	it('drop work that was still waiting', async () => {
		const waiting = pdfPageImage(7, 1);
		releasePdfPages();
		await expect(waiting).rejects.toThrow('released');
	});
});
