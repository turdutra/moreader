<script lang="ts">
	// "Scan now" and the scan status of one library; polls every 2 s while a scan is queued/running.
	import { onMount } from 'svelte';
	import { getScanStatus, scanLibrary, type ScanStatus } from '../api/admin';
	import { errorMessage, formatTimestamp, summaryCounts } from '../format';
	import { hasMessage, t } from '../i18n/index.svelte';

	/** The count of a scan under its name in the current language. */
	function countName(label: string): string {
		const key = `web.scan.count.${label.replaceAll(' ', '_')}`;
		return hasMessage(key) ? t(key) : label;
	}

	interface Props {
		libraryId: number;
		libraryName: string;
		/** Called when a scan that was queued or running ends (the item count may have changed). */
		onfinished?: () => void;
	}

	let { libraryId, libraryName, onfinished }: Props = $props();

	const POLL_MS = 2000;

	let status = $state<ScanStatus | null>(null);
	let error = $state<string | null>(null);
	let starting = $state(false);
	let inflight = false;

	const active = $derived(status?.state === 'queued' || status?.state === 'running');
	const counts = $derived(status ? summaryCounts(status.last_summary ?? null) : []);

	async function refresh() {
		if (inflight) return;
		inflight = true;
		try {
			const wasActive = active;
			const next = await getScanStatus(libraryId);
			status = next;
			if (wasActive && next.state === 'idle') onfinished?.();
			error = null;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			inflight = false;
		}
	}

	onMount(refresh);

	$effect(() => {
		if (!active) return;
		const timer = setInterval(refresh, POLL_MS);
		return () => clearInterval(timer);
	});

	async function start(full = false) {
		starting = true;
		error = null;
		try {
			await scanLibrary(libraryId, full);
			// Show "queued" at once; the next poll has the real state.
			status = { ...status, state: 'queued' };
		} catch (e) {
			error = errorMessage(e);
		} finally {
			starting = false;
		}
	}
</script>

<div class="scan">
	<div class="row">
		<button class="btn secondary small" disabled={starting || active} onclick={() => start()}>
			{active ? t('web.scan.scanning') : t('web.scan.now')}<span class="visually-hidden">
				{libraryName}
			</span>
		</button>
		<button
			class="btn secondary small"
			disabled={starting || active}
			title={t('web.scan.fullTitle')}
			onclick={() => start(true)}
		>
			{t('web.scan.full')}<span class="visually-hidden"> {libraryName}</span>
		</button>
		{#if status}
			<span class="state {status.state}" role="status" data-testid="scan-state">
				{t(`web.scan.state.${status.state}`)}
			</span>
		{/if}
	</div>

	{#if status && !active && typeof status.last_finished === 'number'}
		<p class="muted detail">
			{t('web.scan.lastFinished', { when: formatTimestamp(status.last_finished) })}
			{#if counts.length > 0}
				·
				{#each counts as [label, value], i (label)}
					{i > 0 ? ', ' : ''}{value} {countName(label)}
				{/each}
			{/if}
		</p>
	{:else if status && !active}
		<p class="muted detail">{t('web.scan.never')}</p>
	{/if}
	{#if status?.last_error}
		<p class="alert detail" role="alert">
			{t('web.scan.failed', { error: status.last_error })}
		</p>
	{/if}
	{#if error}<p class="alert detail" role="alert">{error}</p>{/if}
</div>

<style>
	.scan {
		display: grid;
		gap: 0.3rem;
	}

	.row {
		flex-wrap: wrap;
	}

	.detail {
		margin: 0;
		font-size: 0.85rem;
	}

	.state {
		font-size: 0.8rem;
		font-weight: 600;
		text-transform: uppercase;
		color: var(--muted);
	}

	.state.queued,
	.state.running {
		color: var(--accent);
	}
</style>
