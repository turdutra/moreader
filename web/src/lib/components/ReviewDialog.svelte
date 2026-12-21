<script lang="ts">
	// Write or change the text of my review. After a new rating it is only an offer ("Skip");
	// reviews are private.
	import { t } from '../i18n/index.svelte';
	import { untrack } from 'svelte';
	import Modal from './Modal.svelte';

	const MAX_BODY = 20000;

	interface Props {
		/** `prompt`: just rated. `edit`: asked for. */
		mode: 'prompt' | 'edit';
		body: string;
		busy?: boolean;
		error?: string | null;
		onsave: (body: string) => void;
		/** Keep what is typed: closing the dialog must not lose it. */
		oninput?: (body: string) => void;
		/** "Skip": the user does not want to write (what was typed is discarded). */
		onskip?: () => void;
		/** Edit mode, with a text: remove it (the rating stays). */
		ondelete?: () => void;
		onclose: () => void;
	}

	let {
		mode,
		body,
		busy = false,
		error = null,
		onsave,
		oninput,
		onskip,
		ondelete,
		onclose
	}: Props = $props();

	let draft = $state(untrack(() => body));
	const had = $derived(body !== '');
</script>

<Modal title={mode === 'prompt' ? t('common.writeOptional') : t('common.yourReview')} {onclose}>
	<form
		onsubmit={(e) => {
			e.preventDefault();
			onsave(draft);
		}}
	>
		<label class="field">
			<span class="visually-hidden">{t('common.yourReview')}</span>
			<textarea
				rows="7"
				maxlength={MAX_BODY}
				placeholder={t('common.reviewPlaceholder')}
				bind:value={draft}
				oninput={() => oninput?.(draft)}
				disabled={busy}></textarea>
			<span class="count">{draft.length} / {MAX_BODY}</span>
		</label>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		<div class="row">
			<button class="btn" type="submit" disabled={busy}>{t('common.save')}</button>
			<button class="btn secondary" type="button" onclick={onskip ?? onclose}>
				{mode === 'prompt' ? t('common.skip') : t('common.cancel')}
			</button>
			{#if mode === 'edit' && had && ondelete}
				<button class="btn secondary delete" type="button" disabled={busy} onclick={ondelete}>
					{t('common.deleteReview')}
				</button>
			{/if}
		</div>
	</form>
</Modal>

<style>
	form {
		display: grid;
		gap: 0.75rem;
	}

	textarea {
		width: 100%;
		resize: vertical;
		line-height: 1.5;
	}

	.count {
		font-size: var(--text-xs);
	}

	.delete {
		margin-left: auto;
	}
</style>
