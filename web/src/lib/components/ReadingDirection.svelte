<script lang="ts">
	// The reading direction of a comic or manga: shown to everyone, changed by an admin
	// (`reading_direction` on PATCH /api/v1/works/{id}, ADR 0012).
	import { setReadingDirection, type ReadingDirection } from '../api/comics';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { readingDirectionLabel } from '../series';

	interface Props {
		workId: number;
		/** What the server says (missing on a server without ADR 0012: left to right). */
		value: ReadingDirection | null | undefined;
		canEdit: boolean;
		/** The server accepted a change. */
		onchanged: () => void;
	}

	let { workId, value, canEdit, onchanged }: Props = $props();

	const OPTIONS: ReadingDirection[] = ['ltr', 'rtl', 'webtoon'];
	let busy = $state(false);
	let error = $state<string | null>(null);

	async function choose(next: ReadingDirection) {
		if (busy || next === (value ?? 'ltr')) return;
		busy = true;
		error = null;
		try {
			await setReadingDirection(workId, next);
			onchanged();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

{#if canEdit}
	<div class="direction" role="group" aria-label={t('common.readingDirection')}>
		{#each OPTIONS as option (option)}
			<button
				class="opt"
				aria-pressed={(value ?? 'ltr') === option}
				disabled={busy}
				onclick={() => choose(option)}
			>
				{readingDirectionLabel(option)}
			</button>
		{/each}
	</div>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
{:else}
	{readingDirectionLabel(value ?? 'ltr')}
{/if}

<style>
	.direction {
		display: inline-flex;
		border: 1px solid var(--border);
		border-radius: 8px;
		overflow: hidden;
	}

	.opt {
		padding: 0.25rem 0.7rem;
		border: 0;
		background: transparent;
		color: var(--text);
		cursor: pointer;
	}

	.opt + .opt {
		border-left: 1px solid var(--border);
	}

	.opt[aria-pressed='true'] {
		background: var(--accent);
		color: var(--accent-text);
	}

	.opt:disabled {
		opacity: 0.6;
		cursor: default;
	}
</style>
