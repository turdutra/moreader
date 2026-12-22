import { beforeEach, describe, expect, it, vi } from 'vitest';
import { createClipping, updateClipping, type ClippingInfo } from '../api/journal';
import { clippingDialogOpen, clippingId, holdClippingDialog } from './dialogs';
import { dismissToast, saveClipping } from './saved.svelte';

vi.mock('../api/journal', () => ({ createClipping: vi.fn(), updateClipping: vi.fn() }));

const info = (extra: Partial<ClippingInfo>) => ({ id: 'mine-0001', ...extra }) as ClippingInfo;
const had = (extra: Partial<ClippingInfo>) =>
	vi.mocked(createClipping).mockResolvedValueOnce(info(extra));

describe('saving a clipping', () => {
	beforeEach(() => {
		vi.mocked(updateClipping)
			.mockReset()
			.mockImplementation(async (id, body) => info({ id, ...(body as object) }));
		dismissToast();
	});

	it('leaves a new one as it is', async () => {
		had({ note: 'words' });
		await saveClipping(1, { id: 'mine-0001', kind: 'quote', note: 'words' });
		expect(updateClipping).not.toHaveBeenCalled();
	});

	it('brings an earlier try, whose answer was lost, up to what is asked now', async () => {
		had({ note: 'first', position_s: 10, span_s: 30 });
		await saveClipping(1, { id: 'mine-0001', kind: 'moment', position_s: 0, span_s: 60 });
		expect(updateClipping).toHaveBeenCalledWith('mine-0001', {
			note: null,
			position_s: 0,
			span_s: 60
		});
	});

	it('adds the note to the clipping a highlight already had, once', async () => {
		had({ id: 'other-001', note: 'old' });
		await saveClipping(1, { id: 'mine-0001', kind: 'quote', note: 'new' });
		expect(updateClipping).toHaveBeenCalledWith('other-001', { note: 'old\nnew' });
		vi.mocked(updateClipping).mockClear();
		had({ id: 'other-001', note: 'old\nnew' });
		await saveClipping(1, { id: 'mine-0001', kind: 'quote', note: 'new' });
		expect(updateClipping).not.toHaveBeenCalled();
	});

	it('says why when the change is refused', async () => {
		had({ note: 'first' });
		vi.mocked(updateClipping).mockRejectedValueOnce(new Error('no'));
		const onerror = vi.fn();
		const made = await saveClipping(1, { id: 'mine-0001', kind: 'quote' }, onerror);
		expect(made).toBeNull();
		expect(onerror).toHaveBeenCalled();
	});
});

describe('clipping dialogs', () => {
	it('are counted while on screen', () => {
		const release = holdClippingDialog();
		expect(clippingDialogOpen()).toBe(true);
		release();
		expect(clippingDialogOpen()).toBe(false);
	});

	it('get a version 4 UUID, also without crypto.randomUUID', () => {
		expect(clippingId()).toMatch(
			/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/
		);
		expect(clippingId()).not.toBe(clippingId());
	});
});
