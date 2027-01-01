<script lang="ts">
	// Edit the details of a book (admins): the fields (which become locked), the cover and, for a
	// comic, the reading direction.
	import { untrack } from 'svelte';
	import { editWork, uploadCover } from '../api/metadata';
	import type { ComicWorkDetail } from '../api/comics';
	import type { WorkDetail } from '../api/works';
	import { errorMessage } from '../format';
	import { t, type MessageKey } from '../i18n/index.svelte';
	import {
		FIELD_LOCKS,
		buildEdit,
		formFromWork,
		hasChanges,
		isLocked,
		namesText,
		splitNames,
		type EditForm
	} from '../metadata';
	import { allGenres, genreName, MAX_GENRES } from '../library/genres';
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

	const FIELD_NAMES: Record<string, MessageKey> = {
		title: 'common.title',
		subtitle: 'common.subtitle',
		description: 'common.description',
		series: 'common.seriesOne',
		language: 'common.language',
		published_year: 'common.year',
		authors: 'common.authors',
		narrators: 'common.narrators',
		genres: 'web.series.genres',
		tags: 'web.series.tags',
		cover: 'common.cover',
		reading_direction: 'common.readingDirection'
	};

	/** ISBN and ASIN are the same in every language. */
	function fieldName(field: string): string {
		if (field === 'isbn' || field === 'asin') return field.toUpperCase();
		const key = FIELD_NAMES[field];
		return key ? t(key) : field;
	}

	let busy = $state(false);
	let error = $state<string | null>(null);
	let note = $state<string | null>(null);
	let form = $state<EditForm>(untrack(() => formFromWork(work)));
	let unlock = $state<string[]>([]);
	let file = $state<File | null>(null);

	const genres = $derived(splitNames(form.genres));
	const genreChoices = $derived(
		[...new Set([...allGenres(), ...genres])].sort((a, b) =>
			genreName(a).localeCompare(genreName(b))
		)
	);

	function setGenre(slug: string, on: boolean) {
		form.genres = namesText(on ? [...genres, slug] : genres.filter((g) => g !== slug));
	}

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
			note = t('web.edit.nothing');
			return;
		}
		void run(async () => {
			await editWork(work.id, built.edit);
			onchanged(t('web.edit.saved'));
			onclose();
		});
	}

	function upload(event: SubmitEvent) {
		event.preventDefault();
		if (!file) {
			error = t('web.edit.chooseImage');
			return;
		}
		const chosen = file;
		void run(async () => {
			await uploadCover(work.id, chosen);
			onchanged(t('web.edit.coverReplaced'));
			onclose();
		});
	}

	function unlockCover() {
		void run(async () => {
			await editWork(work.id, { unlock: ['cover'] });
			note = t('web.edit.coverUnlocked');
			onchanged(note);
		});
	}
</script>

<Modal title={t('common.editDetails').replace('…', '')} wide {onclose}>
	<form class="edit" onsubmit={save}>
		<p class="muted hint">{t('web.edit.intro')}</p>
		<div class="grid">
			{#snippet lock(field: keyof EditForm)}
				{#if lockMark(field)}<span title={t('web.edit.locked')}>🔒</span>{/if}
			{/snippet}
			<label class="field wide">
				<span>{t('common.title')} {@render lock('title')}</span>
				<input bind:value={form.title} maxlength="500" required />
			</label>
			<label class="field wide">
				<span>{t('common.subtitle')} {@render lock('subtitle')}</span>
				<input bind:value={form.subtitle} maxlength="500" />
			</label>
			<label class="field">
				<span>{t('web.edit.authorsLines')} {@render lock('authors')}</span>
				<textarea bind:value={form.authors} rows="3"></textarea>
			</label>
			<label class="field">
				<span>{t('web.edit.narratorsLines')} {@render lock('narrators')}</span>
				<textarea bind:value={form.narrators} rows="3"></textarea>
			</label>
			<label class="field">
				<span>{t('common.seriesOne')} {@render lock('seriesName')}</span>
				<input bind:value={form.seriesName} maxlength="300" />
			</label>
			<label class="field">
				<span>{t('web.edit.position')}</span>
				<input
					bind:value={form.seriesIndex}
					inputmode="decimal"
					placeholder={t('web.edit.positionHint')}
				/>
			</label>
			<label class="field">
				<span>{t('common.language')} {@render lock('language')}</span>
				<input bind:value={form.language} maxlength="16" placeholder="en" />
			</label>
			<label class="field">
				<span>{t('common.year')} {@render lock('publishedYear')}</span>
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
				<span>{t('common.description')} {@render lock('description')}</span>
				<textarea bind:value={form.description} rows="6" maxlength="20000"></textarea>
			</label>
			<fieldset class="wide genres">
				<legend>{t('web.edit.genres', { max: MAX_GENRES })} {@render lock('genres')}</legend>
				{#each genreChoices as slug (slug)}
					<label class="check">
						<input
							type="checkbox"
							checked={genres.includes(slug)}
							disabled={!genres.includes(slug) && genres.length >= MAX_GENRES}
							onchange={(e) => setGenre(slug, e.currentTarget.checked)}
						/>
						{genreName(slug)}
					</label>
				{/each}
			</fieldset>
			<label class="field wide">
				<span>{t('web.edit.tagsLines')} {@render lock('tags')}</span>
				<textarea bind:value={form.tags} rows="3"></textarea>
			</label>
		</div>

		{#if work.locked_fields.length > 0}
			<fieldset>
				<legend>{t('web.edit.lockedFields')}</legend>
				{#each work.locked_fields as field (field)}
					<label class="check">
						<input type="checkbox" bind:group={unlock} value={field} />
						{fieldName(field)}
					</label>
				{/each}
			</fieldset>
		{/if}

		<div class="row">
			<button class="btn" type="submit" disabled={busy}>{t('common.save')}</button>
			<button class="btn secondary" type="button" onclick={onclose}>{t('common.cancel')}</button>
		</div>
	</form>

	{#if comic}
		<div class="direction">
			<strong>{t('common.readingDirection')}</strong>
			<ReadingDirection
				workId={work.id}
				value={(work as ComicWorkDetail).reading_direction}
				canEdit
				onchanged={() => onchanged(t('web.edit.directionSaved'))}
			/>
		</div>
	{/if}

	<form class="edit" onsubmit={upload}>
		<label class="field">
			<span>
				{t('web.edit.coverLabel')}
				{#if isLocked(work, 'cover')}<span title={t('web.edit.locked')}>🔒</span>{/if}
			</span>
			<input
				type="file"
				accept="image/jpeg,image/png,image/webp,image/gif"
				onchange={(e) => (file = e.currentTarget.files?.[0] ?? null)}
			/>
		</label>
		<p class="muted hint">{t('web.edit.coverNote')}</p>
		<div class="row">
			<button class="btn secondary" type="submit" disabled={busy || !file}>
				{t('web.edit.upload')}
			</button>
			{#if isLocked(work, 'cover')}
				<button class="btn secondary" type="button" disabled={busy} onclick={unlockCover}>
					{t('web.edit.unlock')}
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

	.genres {
		max-height: 10rem;
		overflow-y: auto;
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
