<script lang="ts">
	// The Library's search box, with its own ✕ and the Filter button at its end (ADR 0036).
	import { t } from '../../i18n/index.svelte';

	interface Props {
		value: string;
		/** The input, for the page to ask whether the user is typing in it. */
		input?: HTMLInputElement;
		oninput: () => void;
		onclear: () => void;
		/** How many filters are on. */
		count: number;
		/** Left out where the server cannot filter. */
		onfilter?: () => void;
	}

	let {
		value = $bindable(),
		input = $bindable(),
		oninput,
		onclear,
		count,
		onfilter
	}: Props = $props();

	const filterLabel = $derived(
		count > 0 ? t('web.library.filterCount', { count }) : t('web.library.filter')
	);

	function clear() {
		onclear();
		input?.focus();
	}
</script>

<div class="field">
	<label class="visually-hidden" for="search">{t('web.library.searchLabel')}</label>
	<input
		id="search"
		type="search"
		placeholder={t('web.library.searchPlaceholder')}
		autocomplete="off"
		bind:this={input}
		bind:value
		{oninput}
	/>
	{#if value !== ''}
		<button
			class="inside"
			type="button"
			aria-label={t('common.clearSearch')}
			title={t('common.clearSearch')}
			onclick={clear}
		>
			<svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
				<path d="M6 6l12 12M18 6L6 18" stroke="currentColor" stroke-width="2" />
			</svg>
		</button>
	{/if}
	{#if onfilter}
		<button
			class="inside"
			type="button"
			aria-haspopup="dialog"
			aria-label={filterLabel}
			title={filterLabel}
			onclick={onfilter}
		>
			<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true">
				<path fill="currentColor" d="M10 18h4v-2h-4v2zM3 6v2h18V6H3zm3 7h12v-2H6v2z" />
			</svg>
			{#if count > 0}<span class="badge" aria-hidden="true">{count}</span>{/if}
		</button>
	{/if}
</div>

<style>
	/* The box is what looks like the field; the input inside has no frame of its own. */
	.field {
		display: flex;
		flex: 1 1 14rem;
		align-items: center;
		min-width: 0;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-sm);
		background: var(--surface);
	}

	.field:has(input:focus-visible) {
		outline: 2px solid var(--focus);
		border-color: var(--focus);
	}

	input {
		flex: 1;
		width: 100%;
		min-height: 44px;
		border: 0;
		background: transparent;
		text-overflow: ellipsis;
	}

	input:focus-visible {
		outline: none;
	}

	/* The ✕ is ours: it is there in every browser and can be reached with the keyboard. */
	input::-webkit-search-cancel-button {
		appearance: none;
	}

	.inside {
		position: relative;
		display: grid;
		flex: none;
		place-items: center;
		width: 44px;
		height: 44px;
		padding: 0;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--text);
		cursor: pointer;
	}

	.inside:hover {
		background: var(--accent-soft);
	}

	.badge {
		position: absolute;
		top: 4px;
		right: 2px;
		min-width: 1.1rem;
		padding: 0 0.25rem;
		border-radius: var(--radius-pill);
		background: var(--accent);
		color: var(--accent-text);
		font-size: 0.7rem;
		font-weight: var(--weight-bold);
		line-height: 1.1rem;
		text-align: center;
	}
</style>
