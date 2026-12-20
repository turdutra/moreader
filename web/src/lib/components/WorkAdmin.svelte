<script lang="ts">
	// What an admin can do with one work: edit its fields (they become locked), find metadata,
	// match again, upload a cover and merge another book into this one.
	import { editWork, matchWork, mergeWorks, uploadCover, type MatchState } from '../api/metadata';
	import { listWorks, type WorkDetail, type WorkSummary } from '../api/works';
	import { errorMessage, groupCredits, joinNames } from '../format';
	import {
		FIELD_LOCKS,
		buildEdit,
		formFromWork,
		hasChanges,
		isLocked,
		matchResultText,
		type EditForm
	} from '../metadata';
	import { refreshInboxCount } from '../inbox.svelte';
	import MetadataSearch from './MetadataSearch.svelte';

	interface Props {
		work: WorkDetail;
		/** The work changed on the server (reload it and its files). */
		onchanged: () => void;
	}

	let { work, onchanged }: Props = $props();

	type Panel = 'edit' | 'find' | 'cover' | 'merge' | null;
	let panel = $state<Panel>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);
	let note = $state<string | null>(null);

	const STATE_LABELS: Record<MatchState, string> = {
		unmatched: 'Not matched yet',
		auto_matched: 'Matched automatically',
		needs_review: 'Needs review (in the Inbox)',
		confirmed: 'Matched by you',
		no_match: 'Marked as having no match'
	};

	const FIELD_NAMES: Record<string, string> = {
		title: 'Title',
		subtitle: 'Subtitle',
		description: 'Description',
		series: 'Series',
		language: 'Language',
		isbn: 'ISBN',
		asin: 'ASIN',
		published_year: 'Year',
		authors: 'Authors',
		narrators: 'Narrators',
		cover: 'Cover'
	};

	function open(next: Panel) {
		panel = panel === next ? null : next;
		error = null;
		note = null;
		if (panel === 'edit') {
			form = formFromWork(work);
			unlock = [];
		}
	}

	async function run(action: () => Promise<string | void>) {
		busy = true;
		error = null;
		note = null;
		try {
			const message = await action();
			if (message) note = message;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	// --- edit ---
	// Filled when the panel opens.
	// svelte-ignore state_referenced_locally
	let form = $state<EditForm>(formFromWork(work));
	let unlock = $state<string[]>([]);

	function lockMark(field: keyof EditForm): boolean {
		return isLocked(work, FIELD_LOCKS[field]);
	}

	function save(event: SubmitEvent) {
		event.preventDefault();
		const built = buildEdit(work, form, unlock);
		if (built.errors.length > 0) {
			error = built.errors.join(' ');
			return;
		}
		if (!hasChanges(built.edit)) {
			note = 'Nothing changed.';
			return;
		}
		void run(async () => {
			await editWork(work.id, built.edit);
			panel = null;
			onchanged();
			return 'Saved. The fields you changed are locked: matching will not overwrite them.';
		});
	}

	// --- match again ---
	function rematch() {
		void run(async () => {
			const r = await matchWork(work.id);
			onchanged();
			void refreshInboxCount();
			return matchResultText(r.result, r.message);
		});
	}

	// --- cover ---
	let file = $state<File | null>(null);

	function upload(event: SubmitEvent) {
		event.preventDefault();
		if (!file) {
			error = 'Choose an image first.';
			return;
		}
		const chosen = file;
		void run(async () => {
			await uploadCover(work.id, chosen);
			file = null;
			panel = null;
			onchanged();
			return 'Cover replaced and locked.';
		});
	}

	function unlockCover() {
		void run(async () => {
			await editWork(work.id, { unlock: ['cover'] });
			onchanged();
			return 'The cover can be replaced by matching again.';
		});
	}

	// --- merge ---
	let mergeQuery = $state('');
	let mergeResults = $state<WorkSummary[] | null>(null);
	let mergeTarget = $state<WorkSummary | null>(null);

	function searchWorks(event: SubmitEvent) {
		event.preventDefault();
		mergeTarget = null;
		void run(async () => {
			const page = await listWorks({ q: mergeQuery, limit: 10 });
			mergeResults = page.items.filter((w) => w.id !== work.id);
		});
	}

	function merge() {
		const other = mergeTarget;
		if (!other) return;
		void run(async () => {
			await mergeWorks(work.id, [other.id]);
			mergeTarget = null;
			mergeResults = null;
			mergeQuery = '';
			panel = null;
			onchanged();
			void refreshInboxCount();
			return `“${other.title}” was merged into this book.`;
		});
	}

	function byline(w: WorkSummary): string {
		const groups = groupCredits(w.authors);
		return joinNames(groups.authors.length > 0 ? groups.authors : w.authors);
	}

	const authorsText = $derived(joinNames(groupCredits(work.authors).authors) || '');
</script>

<section class="card admin" aria-label="Edit this book">
	<div class="bar">
		<strong>Admin</strong>
		{#if work.match_state}<span class="muted state">{STATE_LABELS[work.match_state]}</span>{/if}
		<span class="spacer"></span>
		<button
			class="btn secondary small"
			aria-pressed={panel === 'edit'}
			onclick={() => open('edit')}
		>
			Edit
		</button>
		<button
			class="btn secondary small"
			aria-pressed={panel === 'find'}
			onclick={() => open('find')}
		>
			Find metadata
		</button>
		<button class="btn secondary small" disabled={busy} onclick={rematch}>Match again</button>
		<button
			class="btn secondary small"
			aria-pressed={panel === 'cover'}
			onclick={() => open('cover')}
		>
			Cover
		</button>
		<button
			class="btn secondary small"
			aria-pressed={panel === 'merge'}
			onclick={() => open('merge')}
		>
			Merge with…
		</button>
	</div>

	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if note}<p class="alert ok" role="status">{note}</p>{/if}

	{#if panel === 'edit'}
		<form class="edit" onsubmit={save}>
			<p class="muted hint">
				Fields you change are locked (🔒): metadata from the providers will not overwrite them. Your
				book files are never changed.
			</p>
			<div class="grid">
				<label class="field wide">
					<span>
						Title {#if lockMark('title')}<span class="lock" title="Locked">🔒</span>{/if}
					</span>
					<input bind:value={form.title} maxlength="500" required />
				</label>
				<label class="field wide">
					<span>
						Subtitle {#if lockMark('subtitle')}<span class="lock" title="Locked">🔒</span>{/if}
					</span>
					<input bind:value={form.subtitle} maxlength="500" />
				</label>
				<label class="field">
					<span>
						Authors (one per line) {#if lockMark('authors')}<span class="lock" title="Locked">
								🔒
							</span>{/if}
					</span>
					<textarea bind:value={form.authors} rows="3"></textarea>
				</label>
				<label class="field">
					<span>
						Narrators (one per line) {#if lockMark('narrators')}<span class="lock" title="Locked">
								🔒
							</span>{/if}
					</span>
					<textarea bind:value={form.narrators} rows="3"></textarea>
				</label>
				<label class="field">
					<span>
						Series {#if lockMark('seriesName')}<span class="lock" title="Locked">🔒</span>{/if}
					</span>
					<input bind:value={form.seriesName} maxlength="300" />
				</label>
				<label class="field">
					<span>Position in the series</span>
					<input bind:value={form.seriesIndex} inputmode="decimal" placeholder="e.g. 2 or 2.5" />
				</label>
				<label class="field">
					<span>
						Language {#if lockMark('language')}<span class="lock" title="Locked">🔒</span>{/if}
					</span>
					<input bind:value={form.language} maxlength="16" placeholder="en" />
				</label>
				<label class="field">
					<span>
						Year {#if lockMark('publishedYear')}<span class="lock" title="Locked">🔒</span>{/if}
					</span>
					<input bind:value={form.publishedYear} inputmode="numeric" maxlength="4" />
				</label>
				<label class="field">
					<span>
						ISBN {#if lockMark('isbn')}<span class="lock" title="Locked">🔒</span>{/if}
					</span>
					<input bind:value={form.isbn} maxlength="40" />
				</label>
				<label class="field">
					<span>
						ASIN {#if lockMark('asin')}<span class="lock" title="Locked">🔒</span>{/if}
					</span>
					<input bind:value={form.asin} maxlength="10" />
				</label>
				<label class="field wide">
					<span>
						Description {#if lockMark('description')}<span class="lock" title="Locked">
								🔒
							</span>{/if}
					</span>
					<textarea bind:value={form.description} rows="6" maxlength="20000"></textarea>
				</label>
			</div>

			{#if work.locked_fields.length > 0}
				<fieldset class="unlock">
					<legend>Locked fields: tick one to let matching change it again</legend>
					{#each work.locked_fields as field (field)}
						<label class="check">
							<input type="checkbox" bind:group={unlock} value={field} />
							{FIELD_NAMES[field] ?? field}
						</label>
					{/each}
				</fieldset>
			{/if}

			<div class="row">
				<button class="btn" type="submit" disabled={busy}>Save</button>
				<button class="btn secondary" type="button" onclick={() => open('edit')}>Cancel</button>
			</div>
		</form>
	{:else if panel === 'find'}
		<MetadataSearch
			workId={work.id}
			title={work.title}
			author={authorsText}
			autoSearch
			onapplied={() => {
				panel = null;
				note = 'Metadata applied. Fields you locked were left alone.';
				onchanged();
				void refreshInboxCount();
			}}
		/>
	{:else if panel === 'cover'}
		<form class="cover-form" onsubmit={upload}>
			<label class="field">
				<span>
					Image (JPEG, PNG, WebP or GIF, up to 8 MB)
					{#if isLocked(work, 'cover')}<span class="lock" title="Locked">🔒</span>{/if}
				</span>
				<input
					type="file"
					accept="image/jpeg,image/png,image/webp,image/gif"
					onchange={(e) => (file = e.currentTarget.files?.[0] ?? null)}
				/>
			</label>
			<p class="muted hint">An uploaded cover is locked: matching will not replace it.</p>
			<div class="row">
				<button class="btn" type="submit" disabled={busy || !file}>Upload</button>
				{#if isLocked(work, 'cover')}
					<button class="btn secondary" type="button" disabled={busy} onclick={unlockCover}>
						Unlock the cover
					</button>
				{/if}
			</div>
		</form>
	{:else if panel === 'merge'}
		<div class="merge">
			<p class="muted hint">
				Find another book that is the same as this one. Its files move into this book and the other
				book is deleted. This book keeps its own title and details.
			</p>
			<form class="row" onsubmit={searchWorks}>
				<label class="field grow">
					<span>Search the library</span>
					<input bind:value={mergeQuery} placeholder="Title or author" />
				</label>
				<button class="btn" type="submit" disabled={busy || mergeQuery.trim() === ''}>
					Search
				</button>
			</form>
			{#if mergeResults !== null}
				{#if mergeResults.length === 0}
					<p class="muted">No other book matches.</p>
				{:else}
					<ul class="pick">
						{#each mergeResults as w (w.id)}
							<li>
								<label>
									<input
										type="radio"
										name="merge"
										value={w.id}
										onchange={() => (mergeTarget = w)}
									/>
									<span class="t">{w.title}</span>
									<span class="muted">{byline(w)}</span>
								</label>
							</li>
						{/each}
					</ul>
				{/if}
			{/if}
			{#if mergeTarget}
				<p>
					Merge <strong>{mergeTarget.title}</strong> into <strong>{work.title}</strong>? This cannot
					be undone.
				</p>
				<div class="row">
					<button class="btn danger" disabled={busy} onclick={merge}>Merge into this book</button>
					<button class="btn secondary" onclick={() => (mergeTarget = null)}>Cancel</button>
				</div>
			{/if}
		</div>
	{/if}
</section>

<style>
	.admin {
		display: grid;
		gap: 0.75rem;
	}

	.bar {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
	}

	.spacer {
		flex: 1;
	}

	.state {
		font-size: 0.875rem;
	}

	.btn[aria-pressed='true'] {
		background: var(--accent);
		color: var(--accent-text);
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 15rem), 1fr));
		gap: 0.75rem;
	}

	.wide {
		grid-column: 1 / -1;
	}

	.hint {
		margin: 0;
		font-size: 0.875rem;
	}

	.edit,
	.cover-form,
	.merge {
		display: grid;
		gap: 0.75rem;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: end;
	}

	.grow {
		flex: 1 1 14rem;
	}

	textarea {
		resize: vertical;
		font: inherit;
	}

	.unlock {
		border: 1px solid var(--border);
		border-radius: 8px;
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 1rem;
	}

	legend {
		font-size: 0.875rem;
		color: var(--muted);
		padding: 0 0.35rem;
	}

	.check {
		display: inline-flex;
		gap: 0.35rem;
		align-items: center;
	}

	.pick {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
	}

	.pick label {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 0.6rem;
		align-items: baseline;
		cursor: pointer;
	}

	.t {
		font-weight: 600;
	}
</style>
