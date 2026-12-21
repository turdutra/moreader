// Tapping a clipping: a moment plays in the mini player, anything else opens the reader at it.
import { goto } from '$app/navigation';
import type { ClippingInfo } from '../api/journal';
import { openAudio } from '../player/player.svelte';
import { readerHref, spotOf } from './clippings';

export function openClipping(c: ClippingInfo): void {
	if (typeof c.item_id !== 'number') return;
	if (c.kind === 'moment') {
		const spot = spotOf(c);
		void openAudio(c.item_id, {
			autoplay: true,
			moment: { at: spot.position ?? 0, span: spot.span }
		});
		return;
	}
	const href = readerHref(c);
	// eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path
	if (href) void goto(href);
}
