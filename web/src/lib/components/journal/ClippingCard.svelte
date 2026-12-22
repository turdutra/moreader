<script lang="ts">
	// One clipping on the wall: the quote in large type, the page or region as a picture, or the
	// moment with its play button. Tapping it opens the reader at the exact place.
	import { resolve } from '$app/paths';
	import { untrack } from 'svelte';
	import type { ClippingEntry } from '../../api/journal';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { clippingPlace } from '../../journal/clippings';
	import { noteDraft, setNoteDraft } from '../../journal/noteDrafts';
	import { session } from '../../session.svelte';
	import Cover from '../Cover.svelte';
	import Menu from '../Menu.svelte';
	import ClippingCrop from './ClippingCrop.svelte';

	interface Props {
		entry: ClippingEntry;
		/** The clipping a link points at. */
		target?: boolean;
		onopen: () => void;
		/** The note as the server has it now (another tab may have changed it). */
		onfresh: () => Promise<string>;
		/** Resolves with null when saved, else why not. */
		onnote: (note: string) => Promise<string | null>;
		ondelete: () => void;
	}

	let { entry, target = false, onopen, onfresh, onnote, ondelete }: Props = $props();

	/** What was being written when this card was last on screen. */
	const kept = untrack(() => noteDraft(session.user?.id, entry.id));
	let editing = $state(kept !== null);
	let confirming = $state(false);
	let draft = $state(untrack(() => kept?.text ?? entry.note ?? ''));
	/** The saved note writing started from. */
	let base = kept?.base ?? '';
	/** The note changed somewhere else: what it says now. */
	let elsewhere = $state<string | null>(null);
	let failed = $state<string | null>(null);
	let saving = $state(false);
	const gone = $derived(typeof entry.item_id !== 'number');
	const place = $derived(clippingPlace(entry));
	const kindName = $derived(t(`web.clippings.kind.${entry.kind}`));
	const label = $derived(`${kindName} · ${entry.work.title} · ${place}`);

	$effect(() => {
		const text = draft;
		if (editing) setNoteDraft(session.user?.id, entry.id, { text, base });
	});

	function close() {
		editing = false;
		setNoteDraft(session.user?.id, entry.id, null);
	}

	async function startEditing() {
		failed = null;
		elsewhere = null;
		try {
			base = await onfresh();
		} catch {
			base = entry.note ?? '';
		}
		draft = base;
		editing = true;
	}

	/** Closes the editor only once the note is stored. */
	async function save(event: Event) {
		event.preventDefault();
		if (saving) return;
		saving = true;
		failed = null;
		try {
			const current = await onfresh();
			// Changed in another tab: say so; saving again replaces it.
			if (current !== base && current !== draft.trim()) {
				base = current;
				elsewhere = current;
				return;
			}
			failed = await onnote(draft);
			if (failed === null) close();
		} catch (e) {
			failed = errorMessage(e);
		} finally {
			saving = false;
		}
	}

	function choose(id: string) {
		if (id === 'note') void startEditing();
		else if (id === 'delete') confirming = true;
	}
</script>

<article
	id="clip-{entry.id}"
	class={['card clip', `kind-${entry.kind}`, { target }]}
	data-testid="clipping"
>
	{#if entry.kind === 'quote'}
		<button class="open quote" type="button" disabled={gone} onclick={onopen}>
			<span class="words">{entry.quote}</span>
		</button>
	{:else if entry.kind === 'moment'}
		<button class="open moment" type="button" disabled={gone} onclick={onopen}>
			<span class="thumb">
				<Cover
					workId={entry.work.id}
					title={entry.work.title}
					hasCover={entry.work.cover_url !== null && entry.work.cover_url !== undefined}
				/>
			</span>
			<span class="play" aria-hidden="true">▶</span>
			<span class="visually-hidden">{t('web.clippings.playMoment')}</span>
			<span class="time">{place}</span>
		</button>
	{:else}
		<button
			class="open picture"
			type="button"
			disabled={gone}
			aria-label={t('web.clippings.openAt', { what: label })}
			onclick={onopen}
		>
			<ClippingCrop clipping={entry} {label} />
		</button>
	{/if}

	{#if editing}
		<form onsubmit={save}>
			<label class="field">
				<span>{t('common.note')}</span>
				<textarea rows="3" maxlength="4000" bind:value={draft}></textarea>
			</label>
			{#if elsewhere !== null}
				<p class="alert warning" role="alert">
					{t('web.clippings.noteChanged', { note: elsewhere })}
				</p>
			{/if}
			{#if failed}<p class="alert" role="alert">{failed}</p>{/if}
			<div class="row">
				<button class="btn small" type="submit" disabled={saving}>{t('common.save')}</button>
				<button class="btn small secondary" type="button" onclick={close}>
					{t('common.cancel')}
				</button>
			</div>
		</form>
	{:else if entry.note}
		<p class="note">{entry.note}</p>
	{/if}

	<footer>
		<span class="source">
			{#if entry.work.gone}
				<span>{entry.work.title}</span>
				<span class="muted">{t('web.journal.gone')}</span>
			{:else}
				<a href={resolve('/works/[id]', { id: String(entry.work.id) })}>{entry.work.title}</a>
			{/if}
			<span class="muted">{kindName}{entry.kind === 'moment' ? '' : ` · ${place}`}</span>
			{#if gone && !entry.work.gone}<span class="muted">{t('web.clippings.fileGone')}</span>{/if}
		</span>
		{#if !gone}
			<button class="btn small secondary open-book" type="button" onclick={onopen}>
				{t('web.clippings.openInBook')}
			</button>
		{/if}
		<Menu
			label={t('web.clippings.actions')}
			sections={[
				{
					id: 'clip',
					items: [
						{ id: 'note', label: t('web.clippings.editNote') },
						{ id: 'delete', label: t('common.delete') }
					]
				}
			]}
			onselect={choose}
			buttonClass="btn small secondary"
			end
		>
			{#snippet icon()}<span aria-hidden="true">⋯</span>{/snippet}
		</Menu>
	</footer>

	{#if confirming}
		<div class="row" role="group" aria-label={t('web.clippings.confirmDelete')}>
			<span>{t('web.clippings.confirmDelete')}</span>
			<button class="btn danger small" type="button" onclick={ondelete}>
				{t('common.delete')}
			</button>
			<button class="btn secondary small" type="button" onclick={() => (confirming = false)}>
				{t('common.cancel')}
			</button>
		</div>
	{/if}
</article>

<style>
	.clip {
		display: grid;
		gap: 0.6rem;
		margin: 0 0 1rem;
		break-inside: avoid;
		scroll-margin: 6rem 0;
	}

	.target {
		border-color: var(--accent);
		box-shadow: 0 0 0 2px var(--accent);
	}

	.open {
		display: block;
		width: 100%;
		border: 0;
		background: none;
		padding: 0;
		color: var(--text);
		text-align: left;
		cursor: pointer;
	}

	.open:disabled {
		cursor: default;
	}

	.words {
		display: block;
		font-family: var(--font-heading);
		font-size: var(--text-xl);
		line-height: 1.35;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		border-left: 4px solid var(--accent);
		padding-left: 0.75rem;
	}

	.moment {
		display: flex;
		gap: 0.75rem;
		align-items: center;
	}

	.thumb {
		flex: 0 0 3.5rem;
		width: 3.5rem;
		min-width: 0;
		overflow: hidden;
	}

	.play {
		display: grid;
		place-items: center;
		width: 2.75rem;
		height: 2.75rem;
		border-radius: 50%;
		background: var(--accent);
		color: var(--accent-text);
	}

	.time {
		font-variant-numeric: tabular-nums;
		font-size: var(--text-lg);
	}

	.note {
		margin: 0;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		font-size: var(--text-sm);
	}

	form {
		display: grid;
		gap: 0.5rem;
	}

	footer {
		display: flex;
		justify-content: space-between;
		gap: 0.75rem;
		align-items: center;
	}

	.open-book {
		margin-left: auto;
		white-space: nowrap;
	}

	.source {
		display: flex;
		flex-wrap: wrap;
		gap: 0.1rem 0.6rem;
		min-width: 0;
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
	}
</style>
