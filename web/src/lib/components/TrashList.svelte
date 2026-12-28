<script lang="ts">
	// The entries of the trash, each with "Restore" and "Delete for good" (asked first, in place).
	import { daysLeft, type TrashEntry } from '../api/trash';
	import { formatBytes, formatTimestamp } from '../format';
	import { t } from '../i18n/index.svelte';
	import { kindLabel } from '../reader/route';

	interface Props {
		entries: TrashEntry[];
		/** Unix seconds. */
		now: number;
		busy?: boolean;
		onrestore: (entry: TrashEntry) => void;
		ondelete: (entry: TrashEntry) => void;
	}

	let { entries, now, busy = false, onrestore, ondelete }: Props = $props();

	let confirming = $state<number | null>(null);

	function facts(entry: TrashEntry): string {
		return [
			entry.library,
			formatBytes(entry.size),
			formatTimestamp(entry.deleted_at),
			entry.deleted_by ? t('common.trashDeletedBy', { name: entry.deleted_by }) : '',
			entry.can_change ? t('common.trashDaysLeft', { count: daysLeft(entry, now) }) : ''
		]
			.filter((f) => f !== '')
			.join(' · ');
	}
</script>

<ul>
	{#each entries as entry (entry.id)}
		<li>
			<div class="what">
				<strong>{entry.title}</strong>
				{#if entry.kind}<span class="muted">{kindLabel(entry.kind)}</span>{/if}
				<div class="muted small">{facts(entry)}</div>
				{#each entry.files.slice(0, 1) as file (file.path)}
					<div class="muted small">
						<code>{file.path}</code>{entry.files.length > 1 ? ` (+${entry.files.length - 1})` : ''}
					</div>
				{/each}
				{#if !entry.can_change}<div class="small">{t('common.trashLocked')}</div>{/if}
			</div>
			{#if confirming === entry.id}
				<div
					class="row"
					role="group"
					aria-label={t('common.deleteForeverTitle', { title: entry.title })}
				>
					<span>{t('common.deleteForeverBody')}</span>
					<button
						class="btn danger small"
						type="button"
						disabled={busy}
						onclick={() => {
							confirming = null;
							ondelete(entry);
						}}
					>
						{t('common.deleteForever')}
					</button>
					<button class="btn secondary small" type="button" onclick={() => (confirming = null)}>
						{t('common.cancel')}
					</button>
				</div>
			{:else if entry.can_change}
				<div class="row">
					<button
						class="btn secondary small"
						type="button"
						disabled={busy}
						onclick={() => onrestore(entry)}
					>
						{t('common.restore')}<span class="visually-hidden"> {entry.title}</span>
					</button>
					<button
						class="btn secondary small"
						type="button"
						disabled={busy}
						onclick={() => (confirming = entry.id)}
					>
						{t('common.deleteForever')}<span class="visually-hidden"> {entry.title}</span>
					</button>
				</div>
			{/if}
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
	}

	.what .small {
		font-size: 0.85rem;
	}
</style>
