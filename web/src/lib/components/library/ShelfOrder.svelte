<script lang="ts">
	// A reading list in its own order (ADR 0036, "My order"): numbered, with buttons that move a
	// book up and down, or take it off the list.
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import {
		listCollectionWorks,
		removeCollectionWork,
		setCollectionOrder,
		type OrganisedWork
	} from '../../api/organise';
	import { errorMessage, groupCredits, joinNames } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { canMoveBy, moveAnnouncement, moveItem, sameOrder } from '../../organise/reorder';
	import Cover from '../Cover.svelte';

	/** A page of the list, and the most the server can reorder at once. */
	const PAGE = 200;
	const CAP = 500;

	interface Props {
		shelfId: number;
		name: string;
		/** A book was taken off. */
		onchanged?: () => void;
	}

	let { shelfId, name, onchanged }: Props = $props();

	let works = $state<OrganisedWork[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let busy = $state(false);
	let error = $state<string | null>(null);
	let note = $state<string | null>(null);
	let announce = $state('');
	let generation = 0;

	async function load(id: number) {
		const mine = ++generation;
		loading = true;
		error = null;
		note = null;
		works = [];
		try {
			const found: OrganisedWork[] = [];
			let count = 0;
			do {
				const page = await listCollectionWorks(id, { limit: PAGE, offset: found.length });
				if (mine !== generation) return;
				count = page.total;
				if (page.items.length === 0) break;
				found.push(...page.items);
			} while (found.length < count && found.length < CAP);
			works = found;
			total = count;
		} catch (e) {
			if (mine === generation) error = errorMessage(e);
		} finally {
			if (mine === generation) loading = false;
		}
	}

	$effect(() => {
		const id = shelfId;
		untrack(() => void load(id));
	});

	async function reorder(from: number, to: number) {
		if (busy) return;
		const before = works;
		const next = moveItem(works, from, to);
		const ids = next.map((w) => w.id);
		if (
			sameOrder(
				ids,
				before.map((w) => w.id)
			)
		)
			return;
		works = next;
		busy = true;
		error = null;
		try {
			await setCollectionOrder(shelfId, ids);
			const at = Math.min(Math.max(0, to), next.length - 1);
			announce = moveAnnouncement(next[at].title, to, next.length);
		} catch (e) {
			works = before;
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	async function remove(work: OrganisedWork) {
		try {
			await removeCollectionWork(shelfId, work.id);
			works = works.filter((w) => w.id !== work.id);
			total = Math.max(0, total - 1);
			note = t('web.shelfOrder.gone', { title: work.title });
			onchanged?.();
		} catch (e) {
			error = errorMessage(e);
		}
	}

	function credit(work: OrganisedWork): string {
		const groups = groupCredits(work.authors);
		return joinNames(groups.authors.length > 0 ? groups.authors : work.authors);
	}
</script>

{#if error}<p class="alert" role="alert">{error}</p>{/if}
{#if note}<p class="alert ok" role="status">{note}</p>{/if}

{#if loading}
	<p class="muted" role="status">{t('common.loading')}</p>
{:else if works.length === 0}
	<p class="muted">{t('web.shelfOrder.empty')}</p>
{:else}
	<ol class="reading-list" aria-label={t('web.shelfOrder.label', { name })}>
		{#each works as work, i (work.id)}
			<li>
				<span class="num" aria-hidden="true">{i + 1}</span>
				<a
					class="thumb"
					href={resolve('/works/[id]', { id: String(work.id) })}
					tabindex="-1"
					aria-hidden="true"
				>
					<Cover
						workId={work.id}
						title={work.title}
						hasCover={work.cover_url !== null && work.cover_url !== undefined}
					/>
				</a>
				<span class="what">
					<a href={resolve('/works/[id]', { id: String(work.id) })}>
						<span class="visually-hidden">{i + 1}. </span>{work.title}
					</a>
					{#if credit(work)}<span class="muted">{credit(work)}</span>{/if}
				</span>
				<span class="row buttons">
					<button
						class="btn secondary small"
						type="button"
						disabled={busy || !canMoveBy(works.length, i, -1)}
						aria-label={t('web.shelfOrder.moveUp', { title: work.title })}
						onclick={() => reorder(i, i - 1)}
					>
						↑
					</button>
					<button
						class="btn secondary small"
						type="button"
						disabled={busy || !canMoveBy(works.length, i, 1)}
						aria-label={t('web.shelfOrder.moveDown', { title: work.title })}
						onclick={() => reorder(i, i + 1)}
					>
						↓
					</button>
					<button class="btn secondary small" type="button" onclick={() => remove(work)}>
						{t('common.remove')}<span class="visually-hidden"> {work.title}</span>
					</button>
				</span>
			</li>
		{/each}
	</ol>
	<span class="visually-hidden" role="status" aria-live="polite">{announce}</span>
	{#if works.length < total}
		<p class="muted">{t('web.shelfOrder.showingFirst', { shown: works.length, total })}</p>
	{/if}
{/if}

<style>
	.reading-list {
		display: grid;
		gap: 0.5rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	li {
		display: grid;
		grid-template-columns: 2rem 3.5rem 1fr auto;
		gap: 0.75rem;
		align-items: center;
		padding: 0.5rem 0.75rem;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}

	.num {
		font-variant-numeric: tabular-nums;
		font-weight: var(--weight-bold);
		color: var(--muted);
		text-align: right;
	}

	.what {
		display: grid;
		gap: 0.1rem;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.buttons {
		justify-content: end;
	}

	@media (max-width: 36rem) {
		li {
			grid-template-columns: 1.5rem 3rem 1fr;
		}

		.buttons {
			grid-column: 1 / -1;
			justify-content: start;
		}
	}
</style>
