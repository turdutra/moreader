<script lang="ts">
	// My highlights, notes and bookmarks in every format of the book, with the Markdown export.
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import { annotationsExportUrl, type Annotation } from '../api/reader2';
	import { audioPositionOf } from '../annotations/list';
	import { AnnotationStore } from '../annotations/store.svelte';
	import type { LoadedItem } from '../bookPage';
	import { t } from '../i18n/index.svelte';
	import { openAudio, seek } from '../player/player.svelte';
	import { kindLabel, readerFor } from '../reader/route';
	import AnnotationsPanel from './AnnotationsPanel.svelte';
	import Modal from './Modal.svelte';

	interface Props {
		workId: number;
		items: LoadedItem[];
		onclose: () => void;
	}

	let { workId, items, onclose }: Props = $props();

	let stores = $state<{ item: LoadedItem['item']; store: AnnotationStore }[]>([]);

	onMount(() => {
		stores = items.map(({ item }) => ({ item, store: new AnnotationStore(item.id) }));
		for (const s of stores) void s.store.load();
	});

	const loading = $derived(stores.some((s) => s.store.loading));
	const total = $derived(stores.reduce((n, s) => n + s.store.list.length, 0));
	const shown = $derived(stores.filter((s) => s.store.list.length > 0 || s.store.error));

	async function jump(itemId: number, kind: string, a: Annotation) {
		onclose();
		if (readerFor(kind) === 'audio') {
			await openAudio(itemId);
			const position = audioPositionOf(a);
			if (position !== null) seek(position);
			return;
		}
		const reader = resolve('/read/[itemId]', { itemId: String(itemId) });
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolve() plus a query
		await goto(`${reader}?annotation=${encodeURIComponent(a.id)}`);
	}
</script>

<Modal title={t('common.notesTitle')} {onclose}>
	{#if total > 0}
		<div>
			<!-- A file download from the server, not a page of the app. -->
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -->
			<a class="btn small secondary" href={annotationsExportUrl(workId)} download>
				{t('web.notes.exportMarkdown')}
			</a>
		</div>
	{/if}
	{#if loading}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else if shown.length === 0}
		<p class="muted">{t('web.notes.empty')}</p>
	{:else}
		{#each shown as { item, store } (item.id)}
			<section aria-label={kindLabel(item.kind)}>
				{#if shown.length > 1}<h3>{kindLabel(item.kind)}</h3>{/if}
				<AnnotationsPanel
					list={store.list}
					error={store.error}
					exportHref={null}
					empty=""
					onjump={(a) => jump(item.id, item.kind, a)}
					onupdate={(a, patch) => void store.update(a.id, patch)}
					ondelete={(a) => void store.remove(a.id)}
				/>
			</section>
		{/each}
	{/if}
</Modal>

<style>
	h3 {
		margin: 0 0 var(--space-2);
		font-size: var(--text-base);
	}
</style>
