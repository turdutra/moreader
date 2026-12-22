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
		/** Left out where there is no default to set (series). */
		ondefault?: (sort: string) => void;
		isDefault?: boolean;
	}

	let { fields, sort, onchoose, ondefault, isDefault = false }: Props = $props();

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
	buttonClass="btn secondary small"
>
	{#snippet icon()}{t('common.sort')} <span aria-hidden="true">{arrow(sort)}</span>{/snippet}
</Menu>
