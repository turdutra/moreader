<script lang="ts">
	// Correct the genres and tags of a book (ADR 0036), for who may identify books. It sends only
	// `genres`, `tags` and `unlock`: the server refuses anything else from who is not an admin.
	import { untrack } from 'svelte';
	import { editWork, type WorkEdit } from '../api/metadata';
	import type { ComicWorkDetail } from '../api/comics';
	import type { WorkDetail } from '../api/works';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { allGenres, genreName, MAX_GENRES } from '../library/genres';
	import {
		AS_FOUND,
		genreLimit,
		MAX_TAG_LENGTH,
		MAX_TAGS,
		termsEdit,
		withTag
	} from '../library/terms';
	import Modal from './Modal.svelte';

	interface Props {
		work: WorkDetail;
		/** The work changed on the server. */
		onchanged: () => void;
		onclose: () => void;
	}

	let { work, onchanged, onclose }: Props = $props();

	const before = untrack(() => {
		const full = work as ComicWorkDetail;
		return { genres: [...(full.genres ?? [])], tags: [...(full.tags ?? [])] };
	});
	const corrected = untrack(() => work.locked_fields.some((f) => f === 'genres' || f === 'tags'));
	let genres = $state([...before.genres]);
	let tags = $state([...before.tags]);
	let typed = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);

	const choices = $derived(
		[...new Set([...allGenres(), ...before.genres])].sort((a, b) =>
			genreName(a).localeCompare(genreName(b))
		)
	);

	function add() {
		tags = withTag(tags, typed);
		typed = '';
	}

	async function send(edit: WorkEdit | null) {
		if (busy) return;
		if (!edit) return onclose();
		busy = true;
		error = null;
		try {
			await editWork(work.id, edit);
			onchanged();
			onclose();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	function save(event: SubmitEvent) {
		event.preventDefault();
		// What is typed and not added yet counts.
		add();
		void send(termsEdit(before, { genres, tags }));
	}
</script>

<Modal title={t('common.genresAndTags')} {onclose}>
	<form onsubmit={save}>
		<p class="muted hint">{t('common.changesForEveryone')}</p>
		<fieldset class="genres">
			<legend>{t('web.edit.genres', { max: MAX_GENRES })}</legend>
			{#each choices as slug (slug)}
				<label class="check">
					<input
						type="checkbox"
						value={slug}
						bind:group={genres}
						disabled={!genres.includes(slug) && genreLimit(genres)}
					/>
					{genreName(slug)}
				</label>
			{/each}
		</fieldset>
		<fieldset>
			<legend>{t('common.tagsUpTo', { max: MAX_TAGS })}</legend>
			{#if tags.length > 0}
				<ul>
					{#each tags as tag (tag)}
						<li>
							<span>{tag}</span>
							<button
								type="button"
								aria-label={t('common.removeNamed', { name: tag })}
								title={t('common.remove')}
								onclick={() => (tags = tags.filter((x) => x !== tag))}
							>
								<span aria-hidden="true">✕</span>
							</button>
						</li>
					{/each}
				</ul>
			{/if}
			<div class="new">
				<input
					aria-label={t('common.newTag')}
					placeholder={t('common.newTag')}
					maxlength={MAX_TAG_LENGTH}
					disabled={tags.length >= MAX_TAGS}
					bind:value={typed}
					onkeydown={(e) => {
						if (e.key !== 'Enter') return;
						e.preventDefault();
						add();
					}}
				/>
				<button
					class="btn secondary small"
					type="button"
					disabled={typed.trim() === '' || tags.length >= MAX_TAGS}
					onclick={add}
				>
					{t('common.add')}
				</button>
			</div>
		</fieldset>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		<div class="actions">
			<button class="btn" type="submit" disabled={busy}>{t('common.save')}</button>
			<button class="btn secondary" type="button" onclick={onclose}>{t('common.cancel')}</button>
			{#if corrected}
				<button
					class="btn secondary found"
					type="button"
					disabled={busy}
					onclick={() => send(AS_FOUND)}
				>
					{t('common.asFound')}
				</button>
			{/if}
		</div>
	</form>
</Modal>

<style>
	form {
		display: grid;
		gap: 0.9rem;
	}

	.hint {
		margin: 0;
		font-size: var(--text-sm);
	}

	fieldset {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem 1rem;
		margin: 0;
		min-width: 0;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}

	.genres {
		max-height: 12rem;
		overflow-y: auto;
	}

	legend {
		padding: 0 0.35rem;
		color: var(--muted);
		font-size: var(--text-sm);
	}

	.check {
		display: inline-flex;
		gap: 0.35rem;
		align-items: center;
	}

	ul {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		width: 100%;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	li {
		display: inline-flex;
		gap: 0.25rem;
		align-items: center;
		padding: 0.15rem 0.25rem 0.15rem 0.75rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
	}

	li button {
		padding: 0.1rem 0.35rem;
		border: 0;
		border-radius: var(--radius-pill);
		background: none;
		color: var(--muted);
		cursor: pointer;
	}

	li button:hover {
		background: var(--accent-soft);
	}

	.new {
		display: flex;
		flex: 1 0 100%;
		gap: 0.5rem;
	}

	.new input {
		flex: 1;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.found {
		margin-left: auto;
	}
</style>
