<script lang="ts">
	// "N clippings in this book" in a reader or the player: a list that goes to each one.
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import { listWorkClippings, type ClippingEntry } from '../api/journal';
	import { formatClock } from '../format';
	import { t } from '../i18n/index.svelte';
	import { clippingPlace } from '../journal/clippings';
	import { openClipping } from '../journal/open';
	import { saved } from '../journal/saved.svelte';
	import Menu from './Menu.svelte';

	interface Props {
		workId: number;
		/** The item on screen: its clippings are shown in place by `onjump`. */
		itemId: number;
		onjump: (clipping: ClippingEntry) => void;
		buttonClass?: string;
		up?: boolean;
	}

	let { workId, itemId, onjump, buttonClass = 'btn', up = false }: Props = $props();

	let list = $state<ClippingEntry[]>([]);
	let total = $state(0);

	$effect(() => {
		const id = workId;
		void saved.version;
		let current = true;
		untrack(() =>
			listWorkClippings(id, { limit: 100 }).then(
				(page) => {
					if (!current) return;
					list = page.items;
					total = page.total;
				},
				() => {}
			)
		);
		return () => {
			current = false;
		};
	});

	const sections = $derived([
		{
			id: 'clips',
			label: t('web.clippings.inBook', { count: total }),
			items: list.map((c) => ({
				id: c.id,
				label: c.quote
					? c.quote.length > 60
						? `${c.quote.slice(0, 60)}…`
						: c.quote
					: c.kind === 'moment'
						? `▶ ${formatClock(c.position_s ?? 0)}`
						: t(`web.clippings.kind.${c.kind}`),
				detail: clippingPlace(c),
				disabled: c.item_id == null
			}))
		},
		{ id: 'more', items: [{ id: 'journal', label: t('web.clippings.openInJournal') }] }
	]);

	function choose(id: string) {
		if (id === 'journal') {
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, plus a query
			void goto(`${resolve('/journal/clippings')}?work=${workId}`);
			return;
		}
		const clipping = list.find((c) => c.id === id);
		if (!clipping) return;
		if (clipping.item_id === itemId) onjump(clipping);
		else openClipping(clipping);
	}
</script>

{#if total > 0}
	<Menu
		label={t('web.clippings.inBook', { count: total })}
		{sections}
		onselect={choose}
		{buttonClass}
		{up}
		end
	>
		{#snippet icon()}<span aria-hidden="true" data-testid="clip-count">✂ {total}</span>{/snippet}
	</Menu>
{/if}
