<script lang="ts">
	// "Repeated pages" of a series (ADR 0039 slice 13): the pictures that are in several of its comics,
	// each with a picture, and whether they are skipped.
	import { onMount } from 'svelte';
	import { getRepeatedPages, hidePage, pageUrl, showPage, type RepeatedGroup } from '../api/comics';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import Modal from './Modal.svelte';

	let { seriesId, onclose }: { seriesId: number; onclose: () => void } = $props();

	let groups = $state.raw<RepeatedGroup[] | null>(null);
	let failure = $state<string | null>(null);
	let busy = $state(false);

	async function load() {
		try {
			groups = await getRepeatedPages(seriesId);
		} catch (e) {
			failure = errorMessage(e);
		}
	}

	onMount(() => void load());

	async function toggle(group: RepeatedGroup) {
		busy = true;
		failure = null;
		const { item_id, index } = group.sample;
		try {
			await (group.hidden ? showPage(item_id, index) : hidePage(item_id, index));
			await load();
		} catch (e) {
			failure = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<Modal title={t('common.repeatedPages')} {onclose} sheet>
	<p class="muted">{t('common.repeatedPagesHelp')}</p>
	{#if failure}<p class="alert" role="alert">{failure}</p>{/if}
	{#if groups === null}
		{#if !failure}<p class="muted" role="status">{t('common.loading')}</p>{/if}
	{:else if groups.length === 0}
		<p>{t('common.repeatedNone')}</p>
	{:else}
		<ul>
			{#each groups as group (`${group.sample.item_id}:${group.sample.index}`)}
				<li>
					<img
						src={pageUrl(group.sample.item_id, group.sample.index, 200)}
						alt={t('common.pageN', { page: group.sample.index + 1 })}
						loading="lazy"
					/>
					<div>
						<span>{t('common.repeatedIn', { count: group.count })}</span>
						<span class="muted">{group.pages.map((p) => p.label).join(', ')}</span>
						{#if group.hidden}<span>{t('common.hiddenPage')}</span>{/if}
					</div>
					<button class="btn small secondary" disabled={busy} onclick={() => toggle(group)}>
						{group.hidden ? t('common.showButton') : t('common.hideButton')}
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</Modal>

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.75rem;
	}

	li {
		display: grid;
		grid-template-columns: 4.5rem minmax(0, 1fr) auto;
		gap: 0.75rem;
		align-items: center;
	}

	li div {
		display: grid;
	}

	li div .muted {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	img {
		width: 100%;
		height: auto;
		border-radius: 3px;
	}
</style>
