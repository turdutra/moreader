<script lang="ts">
	// A grid of books with what ADR 0014 adds to each: selecting, hide / unhide and "Add to
	// folder" in the card menu. The page owns the list; this changes it (through `onchange`) and
	// says what happened (through `onnote` / `onerror`).
	import { hideWorks, unhideWork, type OrganisedWork } from '../api/organise';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { afterHiddenChange } from '../organise/hidden';
	import AddToFolderDialog from './AddToFolderDialog.svelte';
	import WorkCard from './WorkCard.svelte';

	interface Props {
		works: OrganisedWork[];
		total: number;
		/** Hidden works are in the list (marked) rather than gone. */
		showHidden: boolean;
		/** Show the card menus (the server has folders and hiding). */
		menu: boolean;
		selectMode?: boolean;
		selected?: ReadonlySet<number>;
		onselect?: (work: OrganisedWork, selected: boolean) => void;
		/** In a folder: take a work out of it. */
		onremove?: (work: OrganisedWork) => void;
		onchange: (list: { works: OrganisedWork[]; total: number }) => void;
		onnote: (text: string) => void;
		onerror: (text: string) => void;
	}

	let {
		works,
		total,
		showHidden,
		menu,
		selectMode = false,
		selected = new Set<number>(),
		onselect,
		onremove,
		onchange,
		onnote,
		onerror
	}: Props = $props();

	let adding = $state<OrganisedWork | null>(null);

	async function hide(work: OrganisedWork) {
		try {
			await hideWorks([work.id]);
			onchange(afterHiddenChange({ works, total }, [work.id], true, showHidden));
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

	function added(message: string) {
		onnote(message);
	}
</script>

<ul class="grid">
	{#each works as work (work.id)}
		<li>
			<WorkCard
				{work}
				{menu}
				selectable={selectMode}
				selected={selected.has(work.id)}
				{onselect}
				onhide={hide}
				onunhide={unhide}
				onadd={(w) => (adding = w)}
				{onremove}
			/>
		</li>
	{/each}
</ul>

{#if adding}
	<AddToFolderDialog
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
