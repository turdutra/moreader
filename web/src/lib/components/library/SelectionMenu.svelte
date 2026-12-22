<script lang="ts">
	// The ⋮ menu at the end of the Library's search row, for Books and for Series, and what its
	// entries do with the selection (ADR 0028).
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import { hideMany, selectAll, sum, unhideMany, worksOf } from '../../library/actions';
	import type { SelectQuery, SelectView } from '../../library/actions';
	import { MAX_SELECTED, type Selection } from '../../library/selection.svelte';
	import type { MenuSection } from '../../bookPage';
	import AddToFolderDialog from '../AddToFolderDialog.svelte';
	import Menu from '../Menu.svelte';
	import ConfirmHideDialog from './ConfirmHideDialog.svelte';

	interface Props {
		selection: Selection;
		view: SelectView;
		query: SelectQuery;
		/** How many match the search; null while that is not known. */
		total: number | null;
		/** Another value means another search: an answer to the old one is dropped. */
		listKey: string;
		onnote: (text: string, undo?: number[]) => void;
		onerror: (text: string) => void;
		/** Something was hidden, shown or put in a folder. */
		onchanged: () => void;
	}

	let { selection, view, query, total, listKey, onnote, onerror, onchanged }: Props = $props();

	let busy = $state(false);
	let confirming = $state.raw<number[] | null>(null);
	let adding = $state.raw<number[] | null>(null);
	/** Hidden by a try that stopped halfway: Undo after the next try covers them too. */
	let earlier: { epoch: number; ids: number[] } | null = null;

	const showHidden = $derived(query.includeHidden === true);
	const selected = $derived(selection.ids.size);
	// For series only the server knows which works are hidden.
	const mayUnhide = $derived(view === 'books' ? selection.mayHaveHidden(showHidden) : showHidden);

	const sections = $derived.by<MenuSection[]>(() => {
		const all = {
			id: 'all',
			label: t('common.selectAllCount', { count: total ?? 0 }),
			disabled: !total
		};
		if (selected === 0) {
			const start = selection.active ? [] : [{ id: 'select', label: t('web.library.select') }];
			return [{ id: 'select', items: [...start, all] }];
		}
		return [
			{
				id: 'actions',
				items: [
					{ id: 'add', label: t('common.addToFolder') },
					{ id: 'hide', label: t('common.hide') },
					...(mayUnhide ? [{ id: 'unhide', label: t('common.unhide') }] : [])
				]
			},
			{ id: 'select', items: [all, { id: 'clear', label: t('common.clearSelection') }] }
		];
	});

	const tooMany = () => t('web.library.selectionLimit', { count: MAX_SELECTED });
	const partly = (done: number, of: number, error: unknown) =>
		t('web.library.partly', { done, total: of, error: errorMessage(error) });

	/** The works of what is selected, or null (nothing to do, or it was said why). */
	async function works(includeHidden: boolean): Promise<number[] | null> {
		const asked = view;
		const ids = await worksOf(view, [...selection.ids], includeHidden);
		if (asked !== view || selection.ids.size === 0) return null;
		if (ids.length <= MAX_SELECTED) return ids;
		onerror(tooMany());
		return null;
	}

	async function run(action: () => Promise<void>) {
		if (busy) return;
		busy = true;
		try {
			await action();
		} catch (e) {
			onerror(errorMessage(e));
		} finally {
			busy = false;
		}
	}

	async function hide(ids: number[]) {
		const done = await hideMany(ids);
		const before = earlier?.epoch === selection.epoch ? earlier.ids : [];
		const newly = [...before, ...done.results.flat()];
		earlier = done.error === undefined ? null : { epoch: selection.epoch, ids: newly };
		if (done.done.length > 0) onchanged();
		if (done.error === undefined) selection.stop();
		else if (view === 'books') selection.remove(done.done);
		// The note first: an error must stay next to its Undo.
		if (done.error === undefined || newly.length > 0)
			onnote(t('common.hiddenMany', { count: newly.length }), newly);
		if (done.error !== undefined) onerror(partly(done.done.length, ids.length, done.error));
	}

	async function unhide() {
		const ids = await works(true);
		if (!ids) return;
		const done = await unhideMany(ids);
		if (done.done.length > 0) onchanged();
		if (done.error === undefined) {
			selection.stop();
			onnote(t('common.shownMany', { count: sum(done.results) }));
		} else {
			if (view === 'books') selection.remove(done.done);
			onerror(partly(done.done.length, ids.length, done.error));
		}
	}

	async function choose(id: string) {
		// The button stays enabled while something runs, so that it keeps the keyboard focus.
		if (busy) return;
		if (id === 'select') selection.started = true;
		else if (id === 'clear') selection.clear();
		else if (id === 'all')
			await run(async () => {
				const asked = listKey;
				const done = await selectAll(selection, view, query, () => asked === listKey);
				if (done === 'limit') onerror(tooMany());
			});
		else if (id === 'add')
			await run(async () => {
				const ids = await works(showHidden);
				if (ids?.length) adding = ids;
			});
		else if (id === 'hide')
			await run(async () => {
				const ids = await works(false);
				if (!ids) return;
				if (ids.length > 1) confirming = ids;
				else await hide(ids);
			});
		else if (id === 'unhide') await run(unhide);
	}

	function confirmed() {
		const ids = confirming;
		confirming = null;
		if (ids) void run(() => hide(ids));
	}
</script>

<Menu
	label={t('common.moreActions')}
	{sections}
	onselect={(id) => void choose(id)}
	buttonClass="btn secondary small"
	end
>
	{#snippet icon()}<span aria-hidden="true">⋮</span>{/snippet}
</Menu>

{#if confirming}
	<ConfirmHideDialog
		count={confirming.length}
		onconfirm={confirmed}
		onclose={() => (confirming = null)}
	/>
{/if}

{#if adding}
	<AddToFolderDialog
		workIds={adding}
		what={t('common.books', { count: adding.length })}
		onclose={() => (adding = null)}
		ondone={(message) => {
			// The dialog reads the folders again; the list itself did not change.
			selection.stop();
			onnote(message);
		}}
		onpartial={(done, message) => {
			if (view === 'books') selection.remove(done);
			onchanged();
			onerror(message);
		}}
	/>
{/if}
