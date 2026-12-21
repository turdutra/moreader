<script lang="ts">
	// "Move to…": pick the folder this one goes into (or the top level). Choices that would break
	// the tree (itself, its own subfolders, a smart folder, too deep) are listed but cannot be picked.
	import { onMount, untrack } from 'svelte';
	import { moveCollection, type CollectionInfo } from '../api/organise';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { folders, loadFolders, refreshFolders } from '../organise/folders.svelte';
	import { buildTree, canMove, type TreeNode } from '../organise/tree';
	import Modal from './Modal.svelte';

	interface Props {
		folder: CollectionInfo;
		onclose: () => void;
		onmoved: (moved: CollectionInfo) => void;
	}

	let { folder, onclose, onmoved }: Props = $props();

	let choice = $state<string>(
		untrack(() => (folder.parent_id == null ? 'top' : String(folder.parent_id)))
	);
	let busy = $state(false);
	let error = $state<string | null>(null);

	onMount(() => void loadFolders());

	const roots = $derived(buildTree(folders.list));

	interface Option {
		key: string;
		name: string;
		depth: number;
		reason: string | null;
	}

	const options = $derived.by((): Option[] => {
		const out: Option[] = [{ key: 'top', name: t('common.topLevel'), depth: 1, reason: null }];
		const walk = (nodes: readonly TreeNode<CollectionInfo>[]) => {
			for (const n of nodes) {
				if (n.folder.mine) {
					const check = canMove(roots, folder.id, n.folder.id);
					out.push({
						key: String(n.folder.id),
						name: n.folder.name,
						depth: n.depth,
						reason: check.ok ? null : check.reason
					});
					walk(n.children);
				}
			}
		};
		walk(roots);
		return out;
	});

	const unchanged = $derived(
		choice === (folder.parent_id == null ? 'top' : String(folder.parent_id))
	);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (busy || unchanged) return;
		busy = true;
		error = null;
		try {
			const moved = await moveCollection(folder.id, choice === 'top' ? null : Number(choice));
			void refreshFolders();
			onmoved(moved);
			onclose();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}
</script>

<Modal title={t('web.move.title', { name: folder.name })} {onclose}>
	<form onsubmit={submit}>
		<fieldset>
			<legend class="visually-hidden">{t('web.move.place')}</legend>
			{#each options as option (option.key)}
				<label class="opt" style:padding-left="{(option.depth - 1) * 1.1}rem">
					<input
						type="radio"
						name="place"
						value={option.key}
						bind:group={choice}
						disabled={option.reason !== null}
					/>
					<span>{option.name}</span>
					{#if option.reason}<span class="muted small">{option.reason}</span>{/if}
				</label>
			{/each}
		</fieldset>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		<div class="row">
			<button class="btn" type="submit" disabled={busy || unchanged}>{t('common.move')}</button>
			<button class="btn secondary" type="button" onclick={onclose}>{t('common.cancel')}</button>
		</div>
	</form>
</Modal>

<style>
	form {
		display: grid;
		gap: 0.9rem;
	}

	fieldset {
		display: grid;
		gap: 0.1rem;
		margin: 0;
		padding: 0;
		border: 0;
		max-height: 40vh;
		overflow-y: auto;
	}

	.opt {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.25rem 0.5rem;
		padding-block: 0.3rem;
	}

	.small {
		font-size: 0.85rem;
	}
</style>
