<script lang="ts">
	// The "Library" section of the settings: the default sorting and the default filter.
	import { onMount } from 'svelte';
	import { chooseLibrarySort } from '../../account.svelte';
	import { listLibrarySummaries, type LibrarySummary } from '../../api/libraries';
	import { ageRatings } from '../../api/organise';
	import { t } from '../../i18n/index.svelte';
	import { defaultFilters, defaultSort, makeDefault } from '../../library/applied.svelte';
	import { facetChoices, reviewCount } from '../../library/facets';
	import { emptyFilters, type LibraryFilters } from '../../library/filters';
	import { filterLabels } from '../../library/labels';
	import {
		directionKey,
		effectiveSort,
		SORT_NAMES,
		sortText,
		WORK_SORTS
	} from '../../library/sort';
	import { session } from '../../session.svelte';
	import FilterDialog from './FilterDialog.svelte';

	const options = WORK_SORTS.flatMap((field) => [
		{ field, reversed: false },
		{ field, reversed: true }
	]);

	const sort = $derived(sortText(effectiveSort(WORK_SORTS, defaultSort())));
	const filter = $derived(defaultFilters());

	let libraries = $state<LibrarySummary[]>([]);
	onMount(() => {
		listLibrarySummaries().then(
			(list) => (libraries = list),
			() => {}
		);
	});

	let open = $state(false);
	let genres = $state<{ slug: string; count: number }[]>([]);
	let languages = $state<string[]>([]);
	let toReview = $state<number | null>(null);
	let asked = 0;

	function change() {
		open = true;
		if (session.user?.can_identify !== true) return;
		reviewCount(filter ?? emptyFilters()).then(
			(found) => (toReview = found),
			() => {}
		);
	}

	async function count(chosen: LibraryFilters) {
		const mine = ++asked;
		try {
			const found = await facetChoices(chosen, '', null);
			if (mine === asked) ({ genres, languages } = found);
		} catch {
			// The dialog still has what is chosen.
		}
	}
</script>

<section class="card" aria-labelledby="library-defaults-h">
	<h2 id="library-defaults-h">{t('common.library')}</h2>
	<label class="field">
		<span>{t('web.librarySettings.defaultSort')}</span>
		<select value={sort} onchange={(e) => void chooseLibrarySort(e.currentTarget.value)}>
			{#each options as option (sortText(option))}
				<option value={sortText(option)}>
					{t('web.sort.option', {
						field: t(SORT_NAMES[option.field]),
						direction: t(directionKey(option))
					})}
				</option>
			{/each}
		</select>
	</label>
	<p data-testid="default-filter">
		<strong>{t('web.librarySettings.defaultFilter')}</strong>:
		{filter
			? filterLabels(filter, (id) => libraries.find((l) => l.id === id)?.name ?? `#${id}`).join(
					', '
				)
			: t('web.librarySettings.none')}
	</p>
	<div class="row">
		<button class="btn secondary small" type="button" onclick={change}>
			{t('web.librarySettings.change')}
		</button>
		{#if filter}
			<button
				class="btn secondary small"
				type="button"
				onclick={() => void makeDefault(emptyFilters())}
			>
				{t('common.remove')}
			</button>
		{/if}
	</div>
</section>

{#if open}
	<FilterDialog
		defaultOnly
		initial={filter ?? emptyFilters()}
		{libraries}
		{genres}
		{languages}
		ageRatings={ageRatings(session.info)}
		{toReview}
		onchange={(chosen) => void count(chosen)}
		ondefault={(chosen) => {
			void makeDefault(chosen);
			open = false;
		}}
		onclose={() => (open = false)}
	/>
{/if}
