<script lang="ts">
	// The Sort button: a field, chosen again to reverse it, and "Use as default".
	import { t } from '../../i18n/index.svelte';
	import {
		arrow,
		chooseSort,
		directionKey,
		SORT_NAMES,
		sortText,
		type Sort,
		type SortField
	} from '../../library/sort';
	import Menu from '../Menu.svelte';

	interface Props {
		fields: readonly SortField[];
		sort: Sort;
		onchoose: (sort: string) => void;
		/** Left out where there is no default to set. */
		ondefault?: (sort: string) => void;
		isDefault?: boolean;
		/** The button says the order in words, with an icon, and is flush right (the Library). */
		words?: boolean;
	}

	let { fields, sort, onchoose, ondefault, isDefault = false, words = false }: Props = $props();

	const sections = $derived([
		{
			id: 'fields',
			items: fields.map((field) => ({
				id: field,
				label: t(SORT_NAMES[field]),
				checked: field === sort.field,
				detail: field === sort.field ? arrow(sort) : undefined,
				spoken: field === sort.field ? t(directionKey(sort)) : undefined
			}))
		},
		...(ondefault
			? [
					{
						id: 'default',
						items: [{ id: 'default', label: t('web.sort.useDefault'), disabled: isDefault }]
					}
				]
			: [])
	]);

	function choose(id: string) {
		const field = fields.find((f) => f === id);
		if (field) onchoose(sortText(chooseSort(sort, field)));
		else ondefault?.(sortText(sort));
	}
</script>

<Menu
	label={t('web.sort.buttonLabel', {
		field: t(SORT_NAMES[sort.field]),
		direction: t(directionKey(sort))
	})}
	{sections}
	onselect={choose}
	buttonClass={words ? 'btn secondary sort-words' : 'btn secondary small'}
	end={words}
>
	{#snippet icon()}
		{#if words}
			<!-- Only a turned-around order has an arrow: "Recently added" says enough. -->
			{t(SORT_NAMES[sort.field])}
			{#if sort.reversed}<span aria-hidden="true">{arrow(sort)}</span>{/if}
			<svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
				<path fill="currentColor" d="M3 6h18v2H3zm0 5h12v2H3zm0 5h6v2H3z" />
			</svg>
		{:else}
			{t('common.sort')} <span aria-hidden="true">{arrow(sort)}</span>
		{/if}
	{/snippet}
</Menu>

<style>
	:global(.btn.secondary.sort-words) {
		display: inline-flex;
		gap: 0.4rem;
		align-items: center;
		min-height: 44px;
		/* The icon ends where the books end. */
		padding-inline-end: 0.25rem;
		border-color: transparent;
		color: var(--accent);
	}
</style>
