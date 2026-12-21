<script lang="ts">
	// What the book is on disk: per format its length and files, and the identifiers. Folder paths
	// are shown to admins only.
	import type { WorkDetail } from '../api/works';
	import type { LoadedItem } from '../bookPage';
	import { basename, formatBytes, formatClock, formatDuration } from '../format';
	import { t } from '../i18n/index.svelte';
	import { kindLabel } from '../reader/route';
	import Modal from './Modal.svelte';

	interface Props {
		work: WorkDetail;
		items: LoadedItem[];
		admin: boolean;
		onclose: () => void;
	}

	let { work, items, admin, onclose }: Props = $props();

	const facts = $derived(
		[
			[t('common.published'), work.published_year],
			['ISBN', work.isbn],
			['ASIN', work.asin]
		].filter(([, value]) => value !== null && value !== undefined && value !== '')
	);
</script>

<Modal title={t('common.fileDetailsTitle')} wide {onclose}>
	{#if facts.length > 0}
		<dl>
			{#each facts as [name, value] (name)}
				<dt>{name}</dt>
				<dd>{value}</dd>
			{/each}
		</dl>
	{/if}
	{#each items as { item, files, error } (item.id)}
		<section aria-label={kindLabel(item.kind)}>
			<h3>
				{kindLabel(item.kind)}
				{#if item.missing}<span class="flag">{t('common.missing')}</span>{/if}
			</h3>
			<p class="muted">
				{#if item.kind === 'audio' && item.duration_s}
					{t('web.files.hours', { time: formatDuration(item.duration_s) })}
				{:else if item.pages}
					{t('common.pages', { count: item.pages })} ·
				{/if}
				{t('common.files', { count: item.files_count })}
			</p>
			{#if error}<p class="alert" role="alert">{error}</p>{/if}
			<ul>
				{#each files as file (file.id)}
					<li>
						<span class="fname">{admin ? file.path : basename(file.path)}</span>
						<span class="muted num">{formatBytes(file.size)}</span>
						{#if file.duration_s}<span class="muted num">{formatClock(file.duration_s)}</span>{/if}
						{#if file.missing}<span class="flag">{t('common.missing')}</span>{/if}
					</li>
				{/each}
			</ul>
		</section>
	{/each}
</Modal>

<style>
	dl {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 0.25rem 1rem;
		margin: 0;
	}

	dt {
		color: var(--muted);
	}

	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}

	h3 {
		margin: 0;
		font-size: var(--text-base);
	}

	p {
		margin: 0;
	}

	ul {
		list-style: none;
		margin: 0.25rem 0 0;
		padding: 0;
		max-height: 30vh;
		overflow-y: auto;
	}

	li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.75rem;
		padding: 0.25rem 0;
	}

	li + li {
		border-top: 1px solid var(--border);
	}

	.fname {
		flex: 1 1 12rem;
		overflow-wrap: anywhere;
	}

	.num {
		font-variant-numeric: tabular-nums;
		font-size: var(--text-sm);
	}

	.flag {
		color: var(--danger);
		border: 1px solid var(--danger);
		border-radius: var(--radius-pill);
		padding: 0 0.5rem;
		font-size: var(--text-xs);
		font-weight: var(--weight-bold);
		text-transform: uppercase;
	}
</style>
