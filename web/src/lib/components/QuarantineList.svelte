<script lang="ts">
	// The files the scanner set aside (ADR 0017), each with a way to try it again.
	import type { QuarantinedFile } from '../api/admin';
	import { formatTimestamp } from '../format';
	import { hasMessage, t } from '../i18n/index.svelte';

	function reason(file: QuarantinedFile): string {
		const key = `web.quarantine.${file.reason}`;
		return hasMessage(key) ? t(key) : file.message;
	}

	interface Props {
		files: QuarantinedFile[];
		/** The ids being retried. */
		busy?: Record<number, boolean>;
		onretry: (file: QuarantinedFile) => void;
	}

	let { files, busy = {}, onretry }: Props = $props();
</script>

<ul>
	{#each files as file (file.id)}
		<li>
			<div class="what">
				<code>{file.library}: {file.path}</code>
				<div class="muted">{reason(file)} · {formatTimestamp(file.since)}</div>
			</div>
			<button class="btn secondary small" disabled={busy[file.id]} onclick={() => onretry(file)}>
				{t('web.quarantine.retry')}<span class="visually-hidden"> {file.path}</span>
			</button>
		</li>
	{/each}
</ul>

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1rem;
		align-items: center;
		justify-content: space-between;
		padding: 0.6rem 0;
	}

	li + li {
		border-top: 1px solid var(--border);
	}

	.what {
		min-width: 0;
		flex: 1 1 16rem;
		overflow-wrap: anywhere;
		font-size: 0.85rem;
	}
</style>
