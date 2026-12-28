<script lang="ts">
	// Admin: the deleted books (ADR 0030). Shown when a library allows deleting or something is in
	// the trash.
	import {
		deleteForever,
		emptyTrash,
		listTrash,
		restoreEntry,
		type TrashEntry,
		type TrashList as Listing
	} from '../api/trash';
	import { errorMessage, formatBytes } from '../format';
	import { t } from '../i18n/index.svelte';
	import TrashList from './TrashList.svelte';

	interface Props {
		/** A library allows deleting. */
		enabled: boolean;
		/** Change it to read the list again. */
		refresh?: number;
		/** Something left the trash: the libraries' counts changed. */
		onchanged?: () => void;
	}

	let { enabled, refresh = 0, onchanged }: Props = $props();

	let trash = $state<Listing | null>(null);
	let busy = $state(false);
	let emptying = $state(false);
	let error = $state<string | null>(null);
	let note = $state<string | null>(null);

	async function load() {
		try {
			trash = await listTrash();
		} catch (e) {
			error = errorMessage(e);
		}
	}

	$effect(() => {
		void refresh;
		void load();
	});

	/** A link to `/admin#trash` finds this section only once it is there. */
	function arrive(section: HTMLElement) {
		if (location.hash === '#trash') section.scrollIntoView();
	}

	async function run(action: () => Promise<string | null>) {
		if (busy) return;
		busy = true;
		error = note = null;
		try {
			note = await action();
			onchanged?.();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
			await load();
		}
	}

	const restore = (entry: TrashEntry) =>
		run(async () => {
			await restoreEntry(entry.id);
			return t('common.restored', { title: entry.title });
		});

	const remove = (entry: TrashEntry) =>
		run(async () => {
			await deleteForever(entry.id);
			return null;
		});

	const empty = () =>
		run(async () => {
			emptying = false;
			const { kept } = await emptyTrash();
			return kept > 0 ? t('common.emptyTrashKept', { count: kept }) : null;
		});

	const entries = $derived(trash?.entries ?? []);
	const removable = $derived(entries.filter((e) => e.can_change).length);
</script>

{#if enabled || entries.length > 0 || error || note}
	<section class="card" id="trash" aria-labelledby="trash-h" {@attach arrive}>
		<h2 id="trash-h">{t('common.trash')}</h2>
		<p class="muted">{t('common.trashIntro')}</p>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		{#if note}<p class="alert ok" role="status">{note}</p>{/if}
		{#if trash && entries.length === 0}
			<p class="muted">{t('common.trashEmpty')}</p>
		{:else if entries.length > 0}
			<TrashList {entries} now={Date.now() / 1000} {busy} onrestore={restore} ondelete={remove} />
			{#if removable > 0}
				<div class="row end">
					{#if emptying}
						<span>
							{t('common.emptyTrashTitle', { count: removable })}
							{t('common.deleteForeverBody')}
						</span>
						<button class="btn danger small" type="button" disabled={busy} onclick={empty}>
							{t('common.emptyTrash')}
						</button>
						<button class="btn secondary small" type="button" onclick={() => (emptying = false)}>
							{t('common.cancel')}
						</button>
					{:else}
						<button
							class="btn secondary small"
							type="button"
							disabled={busy}
							onclick={() => (emptying = true)}
						>
							{t('common.emptyTrash')}
						</button>
						<span class="muted">{formatBytes(trash?.total_size ?? 0)}</span>
					{/if}
				</div>
			{/if}
		{/if}
	</section>
{/if}

<style>
	.end {
		flex-wrap: wrap;
		margin-top: 0.75rem;
	}
</style>
