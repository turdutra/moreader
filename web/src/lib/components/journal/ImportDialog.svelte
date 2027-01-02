<script lang="ts">
	// "Import…" of the Journal (ADR 0039): choose the file, see what was understood, import, and
	// take it back if it was not what was meant. One dialog, the numbers first.
	import { onMount } from 'svelte';
	import {
		createImport,
		listImports,
		MAX_IMPORT_BYTES,
		previewImport,
		undoImport,
		type ImportInfo,
		type ImportPreview,
		type ImportResult
	} from '../../api/imports';
	import { dateOfTimestamp, formatDate } from '../../dates';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { addedLines, countLines, LINES_SHOWN, lineState, sourceName } from '../../journal/import';
	import Modal from '../Modal.svelte';

	interface Props {
		onclose: () => void;
		/** Something was imported or taken back: the Journal is to be read again. */
		onchanged: () => void;
	}

	let { onclose, onchanged }: Props = $props();

	let file = $state.raw<File | null>(null);
	let options = $state({ reviews: true, shelves: true, to_read: true });
	let preview = $state.raw<ImportPreview | null>(null);
	let result = $state.raw<ImportResult | null>(null);
	let undone = $state(false);
	let earlier = $state.raw<ImportInfo[]>([]);
	let busy = $state<'reading' | 'importing' | 'undoing' | null>(null);
	let error = $state<string | null>(null);
	let asked = 0;

	const added = $derived(preview ? addedLines(preview.counts) : []);

	async function loadEarlier() {
		try {
			earlier = await listImports();
		} catch (e) {
			error = errorMessage(e);
		}
	}

	onMount(() => void loadEarlier());

	/** Read the file again: after it was chosen, and when a tick changes what is taken. */
	async function read() {
		if (!file) return;
		const mine = ++asked;
		error = null;
		if (file.size > MAX_IMPORT_BYTES) {
			preview = null;
			error = t('common.imports.tooBig');
			return;
		}
		busy = 'reading';
		try {
			const found = await previewImport(file, $state.snapshot(options));
			if (mine === asked) preview = found;
		} catch (e) {
			if (mine !== asked) return;
			preview = null;
			error = errorMessage(e);
		}
		if (mine === asked) busy = null;
	}

	function choose(input: HTMLInputElement) {
		file = input.files?.[0] ?? null;
		preview = null;
		void read();
	}

	async function start() {
		if (!file || busy) return;
		busy = 'importing';
		error = null;
		try {
			result = await createImport(file, $state.snapshot(options));
			onchanged();
			await loadEarlier();
		} catch (e) {
			error = errorMessage(e);
		}
		busy = null;
	}

	async function undo(id: number) {
		if (busy) return;
		busy = 'undoing';
		error = null;
		try {
			await undoImport(id);
			if (result?.id === id) undone = true;
			onchanged();
			await loadEarlier();
		} catch (e) {
			error = errorMessage(e);
		}
		busy = null;
	}
</script>

<Modal title={t('common.imports.title')} {onclose} sheet>
	{#if result}
		{#if undone}
			<p role="status">{t('common.imports.undone')}</p>
		{:else if result.id === null || result.id === undefined}
			<p role="status">{t('common.imports.nothingNew')}</p>
		{:else}
			<p role="status">{t('common.imports.done', { count: result.counts.books })}</p>
			<ul>
				{#each addedLines(result.counts) as line (line)}<li>{line}</li>{/each}
			</ul>
			<div>
				<button
					class="btn secondary"
					type="button"
					disabled={busy !== null}
					onclick={() => result?.id != null && void undo(result.id)}
				>
					{t('common.imports.undo')}
				</button>
			</div>
		{/if}
	{:else}
		<p>{t('common.imports.intro')}</p>
		<input
			type="file"
			accept=".csv,text/csv"
			aria-label={t('common.imports.choose')}
			disabled={busy === 'importing'}
			onchange={(e) => choose(e.currentTarget)}
		/>
		{#if busy === 'reading' || busy === 'importing'}
			<p role="status">
				{busy === 'reading' ? t('common.imports.reading') : t('common.imports.running')}
			</p>
		{/if}
		{#if preview}
			<ul class="numbers">
				{#each countLines(preview.counts) as line (line)}<li>{line}</li>{/each}
			</ul>
			{#if preview.counts.new > 0}<p class="muted">{t('common.imports.private')}</p>{/if}
			<fieldset disabled={busy !== null}>
				<label>
					<input type="checkbox" bind:checked={options.reviews} onchange={() => void read()} />
					{t('common.imports.optionReviews')}
				</label>
				<label>
					<input type="checkbox" bind:checked={options.shelves} onchange={() => void read()} />
					{t('common.imports.optionShelves')}
				</label>
				<label>
					<input type="checkbox" bind:checked={options.to_read} onchange={() => void read()} />
					{t('common.imports.optionToRead')}
				</label>
			</fieldset>
			{#if preview.counts.shelves_left_out > 0}
				<p class="muted">
					{t('common.imports.shelvesLeftOut', { count: preview.counts.shelves_left_out })}
				</p>
			{/if}
			<details>
				<summary>{t('common.imports.showBooks')}</summary>
				<ul class="books">
					{#each preview.lines.slice(0, LINES_SHOWN) as line (line.line)}
						<li>
							<strong>{line.title || t('common.imports.line', { line: line.line })}</strong>
							{#if line.author}<span>{line.author}</span>{/if}
							<span class="muted">{lineState(line)}</span>
						</li>
					{/each}
				</ul>
				{#if preview.lines.length > LINES_SHOWN}
					<p class="muted">{t('common.imports.showingFirst', { count: LINES_SHOWN })}</p>
				{/if}
			</details>
			{#if added.length === 0}
				<p role="status">{t('common.imports.nothingNew')}</p>
			{:else}
				<p>{added.join(' · ')}</p>
				<div>
					<button class="btn" type="button" disabled={busy !== null} onclick={start}>
						{t('common.imports.start')}
					</button>
				</div>
			{/if}
		{/if}
	{/if}

	{#if error}<p class="alert" role="alert">{error}</p>{/if}

	{#if !result && earlier.length > 0}
		<details>
			<summary>{t('common.imports.earlier')}</summary>
			<ul class="books">
				{#each earlier as item (item.id)}
					<li class="earlier">
						<span>
							{t('common.imports.entry', {
								source: sourceName(item.source),
								date: formatDate(dateOfTimestamp(item.created_at))
							})}
						</span>
						{#if item.undone_at}
							<span class="muted">{t('common.imports.entryUndone')}</span>
						{:else if item.undo_until}
							<button
								class="btn secondary small"
								type="button"
								disabled={busy !== null}
								onclick={() => void undo(item.id)}
							>
								{t('common.imports.undo')}
							</button>
						{/if}
					</li>
				{/each}
			</ul>
		</details>
	{/if}
</Modal>

<style>
	p,
	ul {
		margin: 0;
	}

	.numbers {
		padding-left: 1.2rem;
	}

	fieldset {
		display: flex;
		flex-wrap: wrap;
		gap: 1rem;
		margin: 0;
		padding: 0;
		border: 0;
	}

	.books {
		max-height: 16rem;
		overflow-y: auto;
		padding: 0;
		list-style: none;
	}

	.books li {
		display: grid;
		padding: 0.35rem 0;
		border-bottom: 1px solid var(--border);
	}

	.books li.earlier {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
	}
</style>
