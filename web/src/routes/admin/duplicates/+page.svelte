<script lang="ts">
	// Admin, Libraries, "Find duplicates" (ADR 0039, 12). Nothing happens by itself: each group is
	// merged, thinned out or set aside by a person.
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import {
		listDuplicates,
		setDifferent,
		type DuplicateGroup,
		type DuplicatePage,
		type DuplicateWork
	} from '../../../lib/api/duplicates';
	import { mergeWorks } from '../../../lib/api/metadata';
	import { getWork, listItemFiles } from '../../../lib/api/works';
	import type { LoadedItem } from '../../../lib/bookPage';
	import DeleteBookDialog from '../../../lib/components/DeleteBookDialog.svelte';
	import DuplicateCard from '../../../lib/components/DuplicateCard.svelte';
	import Modal from '../../../lib/components/Modal.svelte';
	import { twins } from '../../../lib/duplicates';
	import { errorMessage } from '../../../lib/format';
	import { t } from '../../../lib/i18n/index.svelte';

	const LIMIT = 20;

	let page = $state<DuplicatePage | null>(null);
	let offset = $state(0);
	let busy = $state(false);
	let error = $state<string | null>(null);
	let merging = $state<DuplicateGroup | null>(null);
	let stays = $state<number | null>(null);
	let deleting = $state<{ title: string; items: LoadedItem[]; only?: number } | null>(null);

	async function load() {
		page = await listDuplicates(LIMIT, offset);
		// The last group of the last page is gone.
		if (page.groups.length === 0 && offset > 0) {
			offset = Math.max(0, offset - LIMIT);
			await load();
		}
	}

	async function run(action: () => Promise<void>) {
		busy = true;
		error = null;
		try {
			await action();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	onMount(() => void run(load));

	function turn(by: number) {
		offset += by * LIMIT;
		void run(async () => {
			await load();
			window.scrollTo(0, 0);
		});
	}

	function startMerge(group: DuplicateGroup) {
		merging = group;
		stays = group.works[0].id;
	}

	function merge(event: SubmitEvent) {
		event.preventDefault();
		const group = merging;
		const into = stays;
		if (!group || into === null) return;
		merging = null;
		void run(async () => {
			await mergeWorks(
				into,
				group.works.map((w) => w.id).filter((id) => id !== into)
			);
			await load();
		});
	}

	function apart(group: DuplicateGroup) {
		void run(async () => {
			await setDifferent(
				group.works.length === 1
					? { item_ids: twins(group.works[0]) }
					: { work_ids: group.works.map((w) => w.id) }
			);
			await load();
		});
	}

	// The dialog names the files, so they are read first.
	function askDelete(work: DuplicateWork, only?: number) {
		void run(async () => {
			const detail = await getWork(work.id);
			const items = await Promise.all(
				detail.items.map(async (item): Promise<LoadedItem> => {
					try {
						return { item, files: await listItemFiles(item.id), error: null, progress: null };
					} catch (e) {
						return { item, files: [], error: errorMessage(e), progress: null };
					}
				})
			);
			deleting = { title: work.title, items, only };
		});
	}
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('web.duplicates.title') })}</title>
</svelte:head>

<p><a href={resolve('/admin')}>{t('common.admin')}</a></p>
<h1>{t('web.duplicates.title')}</h1>
<p class="muted">{t('web.duplicates.intro')}</p>

{#if error}<p class="alert" role="alert">{error}</p>{/if}
{#if page === null}
	{#if !error}<p class="muted" role="status">{t('common.loading')}</p>{/if}
{:else if page.total === 0}
	<p data-testid="no-duplicates">{t('web.duplicates.empty')}</p>
{:else}
	<p class="muted" role="status">{t('web.duplicates.groups', { count: page.total })}</p>
	{#each page.groups as group (group.works.map((w) => w.id).join('-') + group.reason)}
		<DuplicateCard {group} {busy} onmerge={startMerge} ondelete={askDelete} onapart={apart} />
	{/each}
	{#if page.total > LIMIT}
		<div class="row">
			<button
				class="btn secondary"
				type="button"
				disabled={busy || offset === 0}
				onclick={() => turn(-1)}
			>
				{t('common.previousPage')}
			</button>
			<button
				class="btn secondary"
				type="button"
				disabled={busy || offset + LIMIT >= page.total}
				onclick={() => turn(1)}
			>
				{t('common.nextPage')}
			</button>
		</div>
	{/if}
{/if}

{#if merging}
	<Modal title={t('web.duplicates.mergeWhich')} onclose={() => (merging = null)}>
		<p class="muted">{t('web.duplicates.mergeHint')}</p>
		<form onsubmit={merge}>
			<fieldset>
				<legend class="visually-hidden">{t('web.duplicates.mergeWhich')}</legend>
				{#each merging.works as work (work.id)}
					<label>
						<input type="radio" name="stays" value={work.id} bind:group={stays} />
						<strong>{work.title}</strong>
						<span class="muted">{work.items.map((i) => i.path).join(', ')}</span>
					</label>
				{/each}
			</fieldset>
			<div class="row">
				<button class="btn" type="submit">{t('web.duplicates.mergeConfirm')}</button>
				<button class="btn secondary" type="button" onclick={() => (merging = null)}>
					{t('common.cancel')}
				</button>
			</div>
		</form>
	</Modal>
{/if}

{#if deleting}
	<DeleteBookDialog
		title={deleting.title}
		items={deleting.items}
		only={deleting.only}
		ondeleted={() => void run(load)}
		onclose={() => (deleting = null)}
	/>
{/if}

<style>
	form {
		display: grid;
		gap: 0.75rem;
	}

	fieldset {
		display: grid;
		gap: 0.4rem;
		margin: 0;
		padding: 0;
		border: 0;
	}

	label {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.6rem;
		align-items: baseline;
		overflow-wrap: anywhere;
		cursor: pointer;
	}
</style>
