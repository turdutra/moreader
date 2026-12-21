<script lang="ts">
	// The Inbox: books whose metadata could not be matched with confidence. Accept a candidate,
	// search by hand or say there is no match. Admins only (the server checks too).
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import {
		applyCandidate,
		getInbox,
		markNoMatch,
		matchWork,
		type CandidateInfo,
		type InboxEntry
	} from '../../lib/api/metadata';
	import type { WorkDetail } from '../../lib/api/works';
	import CandidateCard from '../../lib/components/CandidateCard.svelte';
	import Cover from '../../lib/components/Cover.svelte';
	import MetadataSearch from '../../lib/components/MetadataSearch.svelte';
	import Quarantine from '../../lib/components/Quarantine.svelte';
	import { errorMessage, joinNames, groupCredits, joinText, basename } from '../../lib/format';
	import { refreshInboxCount } from '../../lib/inbox.svelte';
	import { matchResultText } from '../../lib/metadata';

	const PAGE = 20;
	const KIND_LABELS = { epub: 'EPUB', pdf: 'PDF', audio: 'Audiobook' } as const;

	let entries = $state<InboxEntry[]>([]);
	let total = $state(0);
	let loading = $state(true);
	let loadingMore = $state(false);
	let error = $state<string | null>(null);
	/** Work ids with a manual search open, busy, and the message of the last action. */
	let searching = $state<Record<number, boolean>>({});
	let busy = $state<Record<number, boolean>>({});
	let notes = $state<Record<number, string>>({});
	let done = $state<string | null>(null);

	async function load(more = false) {
		if (more) loadingMore = true;
		try {
			const page = await getInbox(PAGE, more ? entries.length : 0);
			entries = more ? [...entries, ...page.items] : page.items;
			total = page.total;
			error = null;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			loading = false;
			loadingMore = false;
		}
	}

	onMount(() => {
		void load();
	});

	/** The entry is settled: drop it from the list and update the badge. */
	function settled(workId: number, message: string) {
		entries = entries.filter((e) => e.work_id !== workId);
		total = Math.max(0, total - 1);
		done = message;
		void refreshInboxCount();
	}

	async function accept(entry: InboxEntry, candidate: CandidateInfo) {
		busy[entry.work_id] = true;
		notes[entry.work_id] = '';
		try {
			const work = await applyCandidate(entry.work_id, candidate.provider, candidate.external_id);
			settled(entry.work_id, `“${work.title}” matched.`);
		} catch (e) {
			notes[entry.work_id] = errorMessage(e);
		} finally {
			busy[entry.work_id] = false;
		}
	}

	function appliedByHand(entry: InboxEntry, work: WorkDetail) {
		settled(entry.work_id, `“${work.title}” matched.`);
	}

	async function noMatch(entry: InboxEntry) {
		busy[entry.work_id] = true;
		notes[entry.work_id] = '';
		try {
			await markNoMatch(entry.work_id);
			settled(entry.work_id, `“${entry.title}” marked as having no match.`);
		} catch (e) {
			notes[entry.work_id] = errorMessage(e);
		} finally {
			busy[entry.work_id] = false;
		}
	}

	async function rematch(entry: InboxEntry) {
		busy[entry.work_id] = true;
		notes[entry.work_id] = '';
		try {
			const r = await matchWork(entry.work_id);
			if (r.result === 'applied') {
				settled(entry.work_id, `“${r.work.title}” matched.`);
			} else {
				notes[entry.work_id] = matchResultText(r.result, r.message);
				await load();
			}
		} catch (e) {
			notes[entry.work_id] = errorMessage(e);
		} finally {
			busy[entry.work_id] = false;
		}
	}

	function byline(entry: InboxEntry): string {
		const groups = groupCredits(entry.authors);
		return joinNames(groups.authors.length > 0 ? groups.authors : entry.authors);
	}
</script>

<svelte:head>
	<title>Inbox · moreader</title>
</svelte:head>

<h1>Inbox</h1>
<p class="muted lead">
	Books where no metadata match was clearly right. Pick the matching candidate, search by hand, or
	say there is no match. Nothing is written to your book files.
</p>

{#if done}<p class="alert ok" role="status">{done}</p>{/if}

{#if loading}
	<p class="muted" role="status">Loading…</p>
{:else if error}
	<p class="alert" role="alert">{error}</p>
{:else if entries.length === 0}
	<div class="card">
		<p>Nothing to review. 🎉</p>
		<p class="muted">New books that cannot be matched with confidence will show up here.</p>
	</div>
{:else}
	<p class="muted" role="status">{total} {total === 1 ? 'book' : 'books'} to review.</p>

	{#each entries as entry (entry.work_id)}
		<section class="card entry" aria-label={entry.title}>
			<div class="what">
				<div class="thumb">
					<Cover
						workId={entry.work_id}
						title={entry.title}
						by={byline(entry)}
						hasCover={entry.cover_url !== null && entry.cover_url !== undefined}
					/>
				</div>
				<div class="info">
					<h2>
						<a href={resolve('/works/[id]', { id: String(entry.work_id) })}>{entry.title}</a>
					</h2>
					{#if entry.subtitle}<p class="muted">{entry.subtitle}</p>{/if}
					<p>{byline(entry) || 'Unknown author'}</p>
					{#each entry.items as item (item.id)}
						<p class="where muted">
							<span class="kind">{KIND_LABELS[item.kind]}</span>
							<code>{item.library}: {item.path}</code>
							{#if item.files_count > 1}
								<span>
									({item.files_count} files, e.g. {joinText(item.files.map(basename).slice(0, 2))})
								</span>
							{/if}
						</p>
					{/each}
				</div>
			</div>

			<div class="choices">
				{#if entry.candidates.length === 0}
					<p class="muted">No candidates were found. Search by hand.</p>
				{:else}
					<div class="candidates">
						{#each entry.candidates as candidate (`${candidate.provider}/${candidate.external_id}`)}
							<CandidateCard
								{candidate}
								busy={busy[entry.work_id]}
								onuse={(c) => accept(entry, c)}
							/>
						{/each}
					</div>
				{/if}

				{#if notes[entry.work_id]}
					<p class="alert" role="alert">{notes[entry.work_id]}</p>
				{/if}

				<div class="actions">
					<button
						class="btn secondary small"
						aria-expanded={!!searching[entry.work_id]}
						onclick={() => (searching[entry.work_id] = !searching[entry.work_id])}
					>
						Search by hand
					</button>
					<button
						class="btn secondary small"
						disabled={busy[entry.work_id]}
						onclick={() => rematch(entry)}
					>
						Try again
					</button>
					<button
						class="btn secondary small"
						disabled={busy[entry.work_id]}
						onclick={() => noMatch(entry)}
					>
						No match
					</button>
				</div>

				{#if searching[entry.work_id]}
					<MetadataSearch
						workId={entry.work_id}
						title={entry.title}
						author={byline(entry)}
						autoSearch
						onapplied={(work) => appliedByHand(entry, work)}
					/>
				{/if}
			</div>
		</section>
	{/each}

	{#if entries.length < total}
		<p>
			<button class="btn secondary" disabled={loadingMore} onclick={() => load(true)}>
				{loadingMore ? 'Loading…' : 'Show more'}
			</button>
		</p>
	{/if}
{/if}

<Quarantine />

<style>
	.lead {
		max-width: 60ch;
		margin-top: -0.5rem;
	}

	.entry {
		display: grid;
		grid-template-columns: minmax(12rem, 18rem) 1fr;
		gap: 1rem 1.5rem;
		align-items: start;
	}

	@media (max-width: 52rem) {
		.entry {
			grid-template-columns: 1fr;
		}
	}

	.what {
		display: grid;
		grid-template-columns: 5rem 1fr;
		gap: 0.75rem;
	}

	.info {
		min-width: 0;
	}

	h2 {
		margin: 0 0 0.25rem;
		overflow-wrap: anywhere;
	}

	.info p {
		margin: 0 0 0.25rem;
	}

	.where {
		font-size: 0.85rem;
		overflow-wrap: anywhere;
	}

	.kind {
		font-weight: 600;
		margin-right: 0.35rem;
	}

	.choices {
		display: grid;
		gap: 0.75rem;
		min-width: 0;
	}

	.candidates {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 20rem), 1fr));
		gap: 0.75rem;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}
</style>
