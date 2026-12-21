<script lang="ts">
	// Search inside the open book: results with their surroundings, Enter and Shift+Enter walk
	// through them, the arrow keys move in the list. Nothing is sent to the server.
	import { onDestroy, tick } from 'svelte';
	import { stepIndex, type SearchHit, type SearchUpdate } from '../search/results';
	import { t } from '../i18n/index.svelte';
	import { runSearch } from '../search/run';

	interface Props {
		search: (query: string, signal: AbortSignal) => AsyncIterable<SearchUpdate>;
		onjump: (hit: SearchHit) => void;
		/** Take the outlines off the book. */
		onclear: () => void;
		onclose: () => void;
	}

	let { search, onjump, onclear, onclose }: Props = $props();

	let query = $state('');
	/** The query the list is about. */
	let asked = $state('');
	let hits = $state.raw<SearchHit[]>([]);
	let progress = $state(0);
	let full = $state(false);
	let running = $state(false);
	let failure = $state<string | null>(null);
	let active = $state(-1);
	let controller: AbortController | null = null;
	let input: HTMLInputElement | undefined = $state();
	let listEl: HTMLElement | undefined = $state();

	const summary = $derived(
		t(full ? 'web.reader.matchesFirst' : 'web.reader.matches', {
			count: hits.length,
			query: asked
		})
	);

	export function focus(): void {
		input?.focus();
		input?.select();
	}

	function cancel() {
		controller?.abort();
		controller = null;
		running = false;
	}

	async function start() {
		cancel();
		const wanted = query.trim();
		onclear();
		hits = [];
		active = -1;
		progress = 0;
		full = false;
		failure = null;
		asked = wanted;
		if (wanted === '') return;
		const mine = new AbortController();
		controller = mine;
		running = true;
		try {
			await runSearch(search(wanted, mine.signal), mine.signal, (state) => {
				hits = state.hits;
				progress = state.progress;
				full = state.full;
			});
		} catch {
			if (!mine.signal.aborted) failure = t('web.reader.searchFailed');
		}
		if (controller === mine) running = false;
	}

	function choose(index: number) {
		if (index < 0 || index >= hits.length) return;
		active = index;
		onjump(hits[index]);
		void tick().then(() =>
			listEl?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: 'nearest' })
		);
	}

	function onSubmit(event: SubmitEvent) {
		event.preventDefault();
		if (query.trim() !== asked) void start();
		else choose(stepIndex(active, 1, hits.length));
	}

	function onKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape') {
			event.stopPropagation();
			onclose();
		} else if (event.key === 'Enter' && event.shiftKey && query.trim() === asked) {
			event.preventDefault();
			choose(stepIndex(active, -1, hits.length));
		} else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
			event.preventDefault();
			const buttons = [...(listEl?.querySelectorAll<HTMLButtonElement>('button') ?? [])];
			const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
			const next =
				at < 0 && event.key === 'ArrowUp' ? -1 : at + (event.key === 'ArrowDown' ? 1 : -1);
			if (next < 0) focus();
			else buttons[Math.min(next, buttons.length - 1)]?.focus();
		}
	}

	onDestroy(() => {
		cancel();
		onclear();
	});
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="search" onkeydown={onKeydown} data-testid="search-panel">
	<form onsubmit={onSubmit} role="search">
		<input
			bind:this={input}
			bind:value={query}
			type="search"
			aria-label={t('reader.searchInBook')}
			placeholder={t('reader.searchInBook')}
			autocomplete="off"
		/>
		<button class="btn small" type="submit">{t('common.search')}</button>
	</form>
	<div class="status" role="status">
		{#if running}
			<span>
				{t('reader.searchingFound', {
					percent: Math.round(progress * 100),
					found: hits.length
				})}
			</span>
			<button type="button" class="btn small secondary" onclick={cancel}>{t('reader.stop')}</button>
		{:else if failure}
			<span>{failure}</span>
		{:else if asked !== ''}
			<span>{summary}</span>
		{/if}
	</div>
	{#if hits.length > 0}
		<div class="steps">
			<button
				type="button"
				class="btn small secondary"
				onclick={() => choose(stepIndex(active, -1, hits.length))}
			>
				{t('reader.previous')}
			</button>
			<button
				type="button"
				class="btn small secondary"
				onclick={() => choose(stepIndex(active, 1, hits.length))}
			>
				{t('reader.next')}
			</button>
			<span class="muted">{active + 1 || '–'} / {hits.length}</span>
		</div>
		<ol bind:this={listEl}>
			{#each hits as hit, i (i)}
				<li>
					<button type="button" aria-current={i === active} onclick={() => choose(i)}>
						{#if hit.place}<span class="place muted">{hit.place}</span>{/if}
						<span>{hit.before}<mark>{hit.match}</mark>{hit.after}</span>
					</button>
				</li>
			{/each}
		</ol>
	{/if}
</div>

<style>
	.search {
		display: grid;
		gap: var(--space-2);
		align-content: start;
	}

	form,
	.status,
	.steps {
		display: flex;
		gap: var(--space-2);
		align-items: center;
	}

	input {
		flex: 1;
	}

	.status {
		justify-content: space-between;
		font-size: var(--text-sm);
	}

	ol {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li + li {
		border-top: 1px solid var(--border);
	}

	li button {
		display: grid;
		width: 100%;
		padding: var(--space-2);
		border: 0;
		background: transparent;
		color: var(--text);
		text-align: left;
		cursor: pointer;
		overflow-wrap: anywhere;
	}

	li button:hover,
	li button[aria-current='true'] {
		background: var(--accent-soft);
	}

	.place {
		font-size: var(--text-xs);
	}

	mark {
		background: var(--accent-soft);
		color: var(--accent);
		font-weight: var(--weight-bold);
	}
</style>
