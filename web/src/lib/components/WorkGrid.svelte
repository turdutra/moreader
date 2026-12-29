<script lang="ts">
	// A grid of books (and, in the Library, series cards between them; ADR 0034) with what ADR 0014 and 0028 add to each: selecting, hide / unhide and "Add to
	// shelf" in the card menu. The page owns the list; this changes it (through `onchange`) and
	// says what happened (through `onnote` / `onerror`).
	import type { Snippet } from 'svelte';
	import type { SeriesSummary } from '../api/comics';
	import type { LibraryEntry } from '../api/library';
	import { hideWorks, unhideWork, type OrganisedWork } from '../api/organise';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import type { Selection } from '../library/selection.svelte';
	import { entryKey } from '../library/entries';
	import { afterHiddenChange } from '../organise/hidden';
	import AddToShelfDialog from './AddToShelfDialog.svelte';
	import WorkCard from './WorkCard.svelte';

	interface Props {
		works: OrganisedWork[];
		total: number;
		/** The cards in order, series among them; `works` are the book cards in it. */
		entries?: LibraryEntry[];
		seriesCard?: Snippet<[SeriesSummary]>;
		/** Instead of picking the book itself in `selection` (ranges may cross series cards). */
		onpickwork?: (work: OrganisedWork, on: boolean, range: boolean) => void;
		/** Hidden works are in the list (marked) rather than gone. */
		showHidden: boolean;
		/** Show the card menus (the server has folders and hiding). */
		menu: boolean;
		/** Gives the cards tick boxes. */
		selection?: Selection;
		/** Filtered by one shelf: take a work off it. */
		onremove?: (work: OrganisedWork) => void;
		onchange: (list: { works: OrganisedWork[]; total: number }) => void;
		onnote: (text: string) => void;
		onerror: (text: string) => void;
	}

	let {
		works,
		total,
		entries,
		seriesCard,
		onpickwork,
		showHidden,
		menu,
		selection,
		onremove,
		onchange,
		onnote,
		onerror
	}: Props = $props();

	const cards = $derived<LibraryEntry[]>(entries ?? works.map((work) => ({ work })));

	let adding = $state<OrganisedWork | null>(null);

	async function hide(work: OrganisedWork) {
		try {
			await hideWorks([work.id]);
			onchange(afterHiddenChange({ works, total }, [work.id], true, showHidden));
			if (!showHidden) selection?.remove([work.id]);
			onnote(t('web.work.hiddenNote', { title: work.title }));
		} catch (e) {
			onerror(errorMessage(e));
		}
	}

	async function unhide(work: OrganisedWork) {
		try {
			await unhideWork(work.id);
			onchange(afterHiddenChange({ works, total }, [work.id], false, showHidden));
			onnote(t('web.work.unhiddenNote', { title: work.title }));
		} catch (e) {
			onerror(errorMessage(e));
		}
	}

	function pick(work: OrganisedWork, on: boolean, range: boolean) {
		selection?.pick(work.id, on, range ? works.map((w) => w.id) : undefined);
	}

	function added(message: string) {
		onnote(message);
	}
</script>

<ul class="grid">
	{#each cards as entry (entryKey(entry))}
		<li>
			{#if entry.series}
				{@render seriesCard?.(entry.series)}
			{:else if entry.work}
				<WorkCard
					work={entry.work}
					{menu}
					selecting={selection?.active}
					selected={selection?.ids.has(entry.work.id)}
					onpick={selection ? (onpickwork ?? pick) : undefined}
					onhide={hide}
					onunhide={unhide}
					onadd={(w) => (adding = w)}
					{onremove}
				/>
			{/if}
		</li>
	{/each}
</ul>

{#if adding}
	<AddToShelfDialog
		workIds={[adding.id]}
		what="“{adding.title}”"
		onclose={() => (adding = null)}
		ondone={added}
	/>
{/if}

<style>
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(8.5rem, 1fr));
		gap: 1.25rem 1rem;
		list-style: none;
		margin: 0;
		padding: 0;
	}
</style>
