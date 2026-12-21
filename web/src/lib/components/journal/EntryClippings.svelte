<script lang="ts">
	// "Clippings (N)" under a book's entry: collapsed, loaded when opened.
	import { resolve } from '$app/paths';
	import { listWorkClippings, type ClippingEntry } from '../../api/journal';
	import { errorMessage, formatClock } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { clippingPlace } from '../../journal/clippings';
	import { openClipping } from '../../journal/open';

	interface Props {
		workId: number;
		count: number;
	}

	let { workId, count }: Props = $props();

	let list = $state<ClippingEntry[] | null>(null);
	let error = $state<string | null>(null);

	async function load(open: boolean) {
		if (!open || list) return;
		try {
			list = (await listWorkClippings(workId, { limit: 100 })).items;
			error = null;
		} catch (e) {
			error = errorMessage(e);
		}
	}

	function kindText(c: ClippingEntry): string {
		if (c.quote) return c.quote;
		if (c.kind === 'moment') return `▶ ${formatClock(c.position_s ?? 0)}`;
		return t(`web.clippings.kind.${c.kind}`);
	}
</script>

<details ontoggle={(e) => void load(e.currentTarget.open)} data-testid="entry-clippings">
	<summary>{t('web.journal.clippings', { count })}</summary>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if list}
		<ul>
			{#each list as c (c.id)}
				<li>
					<button type="button" disabled={c.item_id == null} onclick={() => openClipping(c)}>
						<span class={['text', c.quote && 'quote']}>{kindText(c)}</span>
						<span class="muted place">{clippingPlace(c)}</span>
					</button>
					<a href={resolve('/journal/clippings/[id]', { id: c.id })}>
						{t('web.clippings.view')}
					</a>
				</li>
			{/each}
		</ul>
	{:else if !error}
		<p class="muted" role="status">{t('common.loading')}</p>
	{/if}
</details>

<style>
	summary {
		cursor: pointer;
		font-size: var(--text-sm);
		color: var(--muted);
	}

	ul {
		list-style: none;
		margin: 0.4rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}

	li {
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		justify-content: space-between;
		border-left: 3px solid var(--border-strong);
		padding-left: 0.6rem;
	}

	button {
		flex: 1;
		min-width: 0;
		text-align: left;
		border: 0;
		background: none;
		padding: 0.2rem 0;
		color: var(--text);
		cursor: pointer;
	}

	button:disabled {
		cursor: default;
	}

	.text {
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
		overflow-wrap: anywhere;
	}

	.quote {
		font-family: var(--font-heading);
	}

	.place,
	a {
		font-size: var(--text-xs);
	}
</style>
