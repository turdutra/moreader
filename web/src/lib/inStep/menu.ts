// "Read from where you stopped listening" and "Listen from where you stopped reading", in the menu
// of the book page's Read button. Asked for by the reader, so what was declined counts too.
import type { InStep } from '../api/inStep';
import type { LoadedItem, MenuSection } from '../bookPage';
import { t } from '../i18n/index.svelte';
import { listeningOffer, placeOfProgress, readingOffer } from './offer';

export const LISTEN_FROM_READING = 'in-step:listen';

export function inStepSection(
	map: InStep,
	items: LoadedItem[],
	readHref: (itemId: number) => string
): { section: MenuSection | null; listenAt: number | null } {
	const progress = (id: number) => items.find((i) => i.item.id === id)?.progress ?? null;
	const ebook = progress(map.ebook_item_id);
	const audio = progress(map.audio_item_id);
	const section = (id: string, label: string, href?: string): MenuSection => ({
		id: 'in-step',
		items: [{ id, label, href }]
	});
	if (readingOffer(map, placeOfProgress(ebook), ebook, audio)) {
		return {
			section: section(
				'in-step:read',
				t('common.inStep.readFromListening'),
				`${readHref(map.ebook_item_id)}?instep=1`
			),
			listenAt: null
		};
	}
	const offer = listeningOffer(map, audio?.position_s ?? 0, ebook, audio);
	return offer
		? {
				section: section(LISTEN_FROM_READING, t('common.inStep.listenFromReading')),
				listenAt: offer.seconds
			}
		: { section: null, listenAt: null };
}
