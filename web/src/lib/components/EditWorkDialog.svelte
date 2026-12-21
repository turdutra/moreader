<script lang="ts">
	// Edit the details of a book (admins): the fields (which become locked), the cover and, for a
	// comic, the reading direction.
	import { untrack } from 'svelte';
	import { editWork, uploadCover } from '../api/metadata';
	import type { ComicWorkDetail } from '../api/comics';
	import type { WorkDetail } from '../api/works';
	import { errorMessage } from '../format';
	import {
		FIELD_LOCKS,
		buildEdit,
		formFromWork,
		hasChanges,
		isLocked,
		type EditForm
	} from '../metadata';
	import Modal from './Modal.svelte';
	import ReadingDirection from './ReadingDirection.svelte';

	interface Props {
		work: WorkDetail;
		comic: boolean;
		/** The work changed on the server; `note` says what happened. */
		onchanged: (note: string) => void;
		onclose: () => void;
	}

	let { work, comic, onchanged, onclose }: Props = $props();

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

	let busy = $state(false);
	let error = $state<string | null>(null);
	let note = $state<string | null>(null);
	let form = $state<EditForm>(untrack(() => formFromWork(work)));
	let unlock = $state<string[]>([]);
	let file = $state<File | null>(null);

	function lockMark(field: keyof EditForm): boolean {
		return isLocked(work, FIELD_LOCKS[field]);
	}

	async function run(action: () => Promise<void>) {
		busy = true;
		error = null;
		note = null;
		try {
			await action();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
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
			onchanged('Saved. The fields you changed are locked: matching will not overwrite them.');
			onclose();
		});
	}

	function upload(event: SubmitEvent) {
		event.preventDefault();
		if (!file) {
			error = 'Choose an image first.';
			return;
		}
		const chosen = file;
		void run(async () => {
			await uploadCover(work.id, chosen);
			onchanged('Cover replaced and locked.');
			onclose();
		});
	}

	function unlockCover() {
		void run(async () => {
			await editWork(work.id, { unlock: ['cover'] });
			note = 'The cover can be replaced by matching again.';
			onchanged(note);
		});
	}
</script>

<Modal title="Edit details" wide {onclose}>
	<form class="edit" onsubmit={save}>
		<p class="muted hint">
			Fields you change are locked (🔒): metadata from the providers will not overwrite them. Your
			book files are never changed.
		</p>
		<div class="grid">
			{#snippet lock(field: keyof EditForm)}
				{#if lockMark(field)}<span title="Locked">🔒</span>{/if}
			{/snippet}
			<label class="field wide">
				<span>Title {@render lock('title')}</span>
				<input bind:value={form.title} maxlength="500" required />
			</label>
			<label class="field wide">
				<span>Subtitle {@render lock('subtitle')}</span>
				<input bind:value={form.subtitle} maxlength="500" />
			</label>
			<label class="field">
				<span>Authors (one per line) {@render lock('authors')}</span>
				<textarea bind:value={form.authors} rows="3"></textarea>
			</label>
			<label class="field">
				<span>Narrators (one per line) {@render lock('narrators')}</span>
				<textarea bind:value={form.narrators} rows="3"></textarea>
			</label>
			<label class="field">
				<span>Series {@render lock('seriesName')}</span>
				<input bind:value={form.seriesName} maxlength="300" />
			</label>
			<label class="field">
				<span>Position in the series</span>
				<input bind:value={form.seriesIndex} inputmode="decimal" placeholder="e.g. 2 or 2.5" />
			</label>
			<label class="field">
				<span>Language {@render lock('language')}</span>
				<input bind:value={form.language} maxlength="16" placeholder="en" />
			</label>
			<label class="field">
				<span>Year {@render lock('publishedYear')}</span>
				<input bind:value={form.publishedYear} inputmode="numeric" maxlength="4" />
			</label>
			<label class="field">
				<span>ISBN {@render lock('isbn')}</span>
				<input bind:value={form.isbn} maxlength="40" />
			</label>
			<label class="field">
				<span>ASIN {@render lock('asin')}</span>
				<input bind:value={form.asin} maxlength="10" />
			</label>
			<label class="field wide">
				<span>Description {@render lock('description')}</span>
				<textarea bind:value={form.description} rows="6" maxlength="20000"></textarea>
			</label>
		</div>

		{#if work.locked_fields.length > 0}
			<fieldset>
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
			<button class="btn secondary" type="button" onclick={onclose}>Cancel</button>
		</div>
	</form>

	{#if comic}
		<div class="direction">
			<strong>Reading direction</strong>
			<ReadingDirection
				workId={work.id}
				value={(work as ComicWorkDetail).reading_direction}
				canEdit
				onchanged={() => onchanged('Reading direction saved.')}
			/>
		</div>
	{/if}

	<form class="edit" onsubmit={upload}>
		<label class="field">
			<span>
				Cover image (JPEG, PNG, WebP or GIF, up to 8 MB)
				{#if isLocked(work, 'cover')}<span title="Locked">🔒</span>{/if}
			</span>
			<input
				type="file"
				accept="image/jpeg,image/png,image/webp,image/gif"
				onchange={(e) => (file = e.currentTarget.files?.[0] ?? null)}
			/>
		</label>
		<p class="muted hint">An uploaded cover is locked: matching will not replace it.</p>
		<div class="row">
			<button class="btn secondary" type="submit" disabled={busy || !file}>Upload cover</button>
			{#if isLocked(work, 'cover')}
				<button class="btn secondary" type="button" disabled={busy} onclick={unlockCover}>
					Unlock the cover
				</button>
			{/if}
		</div>
	</form>

	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if note}<p class="alert ok" role="status">{note}</p>{/if}
</Modal>

<style>
	.edit {
		display: grid;
		gap: 0.75rem;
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
		font-size: var(--text-sm);
	}

	textarea {
		resize: vertical;
	}

	fieldset {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem 1rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}

	legend {
		font-size: var(--text-sm);
		color: var(--muted);
		padding: 0 0.35rem;
	}

	.check {
		display: inline-flex;
		gap: 0.35rem;
		align-items: center;
	}

	.direction {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 0.75rem;
		align-items: center;
	}
</style>
