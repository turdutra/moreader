<script lang="ts">
	// Make a folder, a reading list or a smart folder, or change one of mine: name, description,
	// who can see it and, for a smart folder, its filter.
	import { onMount, untrack } from 'svelte';
	import type { LibrarySummary } from '../api/libraries';
	import {
		createCollection,
		updateCollection,
		type CollectionInfo,
		type FolderKind,
		type Visibility
	} from '../api/organise';
	import { errorMessage } from '../format';
	import { folders, loadFolders, refreshFolders } from '../organise/folders.svelte';
	import { buildTree, parentChoices } from '../organise/tree';
	import FilterBuilder, { type BuilderState } from './FilterBuilder.svelte';
	import Modal from './Modal.svelte';

	interface Props {
		/** The folder to change; without it a new one is made. */
		folder?: CollectionInfo;
		/** For a new folder: what to start as, and the filter / parent to start with. */
		presetKind?: 'folder' | 'list' | 'smart';
		presetFilter?: unknown | null;
		presetParent?: number | null;
		libraries?: LibrarySummary[];
		ageRatings?: string[];
		onclose: () => void;
		onsaved: (saved: CollectionInfo) => void;
	}

	let {
		folder,
		presetKind = 'folder',
		presetFilter = null,
		presetParent = null,
		libraries = [],
		ageRatings = [],
		onclose,
		onsaved
	}: Props = $props();

	type Type = 'folder' | 'list' | 'smart';
	const editing = untrack(() => folder !== undefined);
	let type = $state<Type>(
		untrack(() =>
			folder ? (folder.kind === 'smart' ? 'smart' : folder.ordered ? 'list' : 'folder') : presetKind
		)
	);
	let name = $state(untrack(() => folder?.name ?? ''));
	let description = $state(untrack(() => folder?.description ?? ''));
	let visibility = $state<Visibility>(untrack(() => folder?.visibility ?? 'private'));
	let parent = $state<string>(untrack(() => (presetParent === null ? '' : String(presetParent))));
	let builder = $state<BuilderState>({ json: null, valid: false, matches: null });
	let busy = $state(false);
	let error = $state<string | null>(null);

	onMount(() => void loadFolders());

	const choices = $derived(parentChoices(buildTree(folders.list)));
	const smart = $derived(type === 'smart');
	const canSave = $derived(
		name.trim() !== '' && !busy && (!smart || (builder.valid && builder.json !== null))
	);
	const startFilter = untrack(() => folder?.filter ?? presetFilter ?? null);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!canSave) return;
		busy = true;
		error = null;
		try {
			const text = description.trim();
			let saved: CollectionInfo;
			if (folder) {
				saved = await updateCollection(folder.id, {
					name: name.trim(),
					description: text === '' ? null : text,
					visibility,
					...(smart ? { filter: builder.json } : { ordered: type === 'list' })
				});
			} else {
				const kind: FolderKind = smart ? 'smart' : 'folder';
				saved = await createCollection({
					name: name.trim(),
					kind,
					parent_id: parent === '' ? null : Number(parent),
					visibility,
					description: text === '' ? null : text,
					...(smart ? { filter: builder.json } : { ordered: type === 'list' })
				});
			}
			void refreshFolders();
			onsaved(saved);
			onclose();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<Modal title={editing ? `Edit “${folder?.name}”` : 'New folder'} {onclose} wide={smart}>
	<form onsubmit={submit}>
		<label class="field">
			Name
			<input bind:value={name} maxlength="200" required />
		</label>

		{#if !editing}
			<label class="field">
				Kind
				<select bind:value={type}>
					<option value="folder">Folder: books I put in it</option>
					<option value="list">Reading list: books in an order I choose</option>
					<option value="smart">Smart folder: books that match a filter</option>
				</select>
			</label>
			<label class="field">
				Inside
				<select bind:value={parent}>
					<option value="">Top level</option>
					{#each choices as c (c.id)}
						<option value={String(c.id)}>{'— '.repeat(c.depth - 1)}{c.name}</option>
					{/each}
				</select>
			</label>
		{:else if !smart}
			<label class="check">
				<input
					type="checkbox"
					checked={type === 'list'}
					onchange={(e) => (type = e.currentTarget.checked ? 'list' : 'folder')}
				/>
				Reading list (keep my order)
			</label>
		{/if}

		<label class="field">
			Description (optional)
			<textarea rows="3" maxlength="5000" bind:value={description}></textarea>
		</label>

		<label class="field">
			Who can see it
			<select bind:value={visibility}>
				<option value="private">Only me</option>
				<option value="shared">Every user of this server, read-only</option>
			</select>
		</label>

		{#if smart}
			<fieldset class="smart">
				<legend>Filter</legend>
				<FilterBuilder
					initial={startFilter}
					{libraries}
					{ageRatings}
					onstate={(s) => (builder = s)}
				/>
			</fieldset>
		{/if}

		{#if error}<p class="alert" role="alert">{error}</p>{/if}

		<div class="row">
			<button class="btn" type="submit" disabled={!canSave}>
				{editing ? 'Save' : 'Create'}
			</button>
			<button class="btn secondary" type="button" onclick={onclose}>Cancel</button>
		</div>
	</form>
</Modal>

<style>
	form {
		display: grid;
		gap: 0.9rem;
	}

	.check {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}

	.smart {
		margin: 0;
		padding: 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}

	legend {
		padding: 0 0.4rem;
		color: var(--muted);
		font-size: var(--text-sm);
	}
</style>
