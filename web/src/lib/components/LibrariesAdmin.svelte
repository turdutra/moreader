<script lang="ts">
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import {
		createLibrary,
		deleteLibrary,
		linkDuplicates,
		listLibraries,
		updateLibrary,
		type LibraryInfo,
		type LibraryKind
	} from '../api/admin';
	import { errorMessage, linkSummary } from '../format';
	import { t, type MessageKey } from '../i18n/index.svelte';
	import Quarantine from './Quarantine.svelte';
	import ScanControl from './ScanControl.svelte';
	import Trash from './Trash.svelte';

	const KIND_LABELS: Record<LibraryKind, MessageKey> = {
		mixed: 'common.mixed',
		ebooks: 'common.ebooks',
		audiobooks: 'common.audiobooks',
		comics: 'common.comics'
	};

	let libraries = $state<LibraryInfo[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);

	let name = $state('');
	let root = $state('');
	let kind = $state<LibraryKind>('mixed');
	let lookups = $state(true);
	let creating = $state(false);
	let createError = $state<string | null>(null);

	// Edit form of one library.
	let editing = $state<number | null>(null);
	let editName = $state('');
	let editRoot = $state('');
	let editKind = $state<LibraryKind>('mixed');
	let editLookups = $state(true);
	let editDelete = $state(false);
	let editError = $state<string | null>(null);
	let saving = $state(false);

	let confirming = $state<number | null>(null);
	let deleting = $state(false);
	/** Counts finished scans, so the list of set-aside files is read again after each. */
	let scans = $state(0);

	let linking = $state(false);
	let linkResult = $state<string | null>(null);
	let linkError = $state<string | null>(null);

	async function link() {
		linking = true;
		linkResult = linkError = null;
		try {
			linkResult = linkSummary(await linkDuplicates());
			await load();
		} catch (e) {
			linkError = errorMessage(e);
		} finally {
			linking = false;
		}
	}

	async function load() {
		try {
			libraries = await listLibraries();
			error = null;
		} catch (e) {
			error = errorMessage(e);
		} finally {
			loading = false;
		}
	}

	onMount(load);

	function scanFinished() {
		scans += 1;
		void load();
	}

	async function create(event: SubmitEvent) {
		event.preventDefault();
		creating = true;
		createError = null;
		try {
			await createLibrary({
				name: name.trim(),
				root: root.trim(),
				kind_hint: kind,
				metadata_lookups: lookups
			});
			name = root = '';
			kind = 'mixed';
			lookups = true;
			await load();
		} catch (e) {
			createError = errorMessage(e);
		} finally {
			creating = false;
		}
	}

	function startEdit(library: LibraryInfo) {
		editing = library.id;
		editName = library.name;
		editRoot = library.root;
		editKind = library.kind_hint ?? 'mixed';
		editLookups = library.metadata_lookups;
		editDelete = library.allow_delete ?? false;
		editError = null;
		confirming = null;
	}

	async function save(event: SubmitEvent, library: LibraryInfo) {
		event.preventDefault();
		saving = true;
		editError = null;
		try {
			await updateLibrary(library.id, {
				name: editName.trim(),
				root: editRoot.trim(),
				kind_hint: editKind,
				metadata_lookups: editLookups,
				// Only a change: the server tries to write to the folder when it is turned on.
				allow_delete: editDelete === (library.allow_delete ?? false) ? undefined : editDelete
			});
			editing = null;
			await load();
		} catch (e) {
			editError = errorMessage(e);
		} finally {
			saving = false;
		}
	}

	async function remove(library: LibraryInfo) {
		deleting = true;
		error = null;
		try {
			await deleteLibrary(library.id);
			confirming = null;
			await load();
		} catch (e) {
			error = errorMessage(e);
			confirming = null;
		} finally {
			deleting = false;
		}
	}
</script>

<section class="card" aria-labelledby="libraries-h">
	<h2 id="libraries-h">{t('common.libraries')}</h2>
	<p class="muted">
		{t('web.libraries.intro1')} <code>/books</code>{t('web.libraries.intro2')}
	</p>
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if loading}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else if libraries.length === 0}
		<p class="muted">{t('web.libraries.noneYet')}</p>
	{:else}
		<ul class="list">
			{#each libraries as library (library.id)}
				<li>
					{#if editing === library.id}
						<form class="edit" onsubmit={(e) => save(e, library)}>
							<div class="fields">
								<label class="field">
									{t('common.name')}
									<input required maxlength="100" bind:value={editName} />
								</label>
								<label class="field">
									{t('web.libraries.folder')}
									<input required bind:value={editRoot} />
								</label>
								<label class="field">
									{t('web.libraries.contents')}
									<select bind:value={editKind}>
										{#each Object.entries(KIND_LABELS) as [value, label] (value)}
											<option {value}>{t(label)}</option>
										{/each}
									</select>
								</label>
							</div>
							<label class="check">
								<input type="checkbox" bind:checked={editLookups} />
								{t('web.libraries.lookups')}
							</label>
							<label class="check">
								<input type="checkbox" bind:checked={editDelete} />
								<span>
									{t('web.libraries.allowDelete')}
									<span class="muted hint">{t('web.libraries.allowDeleteHint')}</span>
								</span>
							</label>
							<div class="row">
								<button class="btn small" type="submit" disabled={saving}>
									{t('common.save')}
								</button>
								<button class="btn secondary small" type="button" onclick={() => (editing = null)}>
									{t('common.cancel')}
								</button>
							</div>
							{#if editError}<p class="alert" role="alert">{editError}</p>{/if}
						</form>
					{:else}
						<div class="what">
							<strong>{library.name}</strong>
							<span class="kind">{t(KIND_LABELS[library.kind_hint ?? 'mixed'])}</span>
							{#if !library.metadata_lookups}<span class="kind">
									{t('web.libraries.noLookups')}
								</span>{/if}
							<div class="muted small">
								<code>{library.root}</code> · {t('web.libraries.items', {
									count: library.item_count
								})}
							</div>
						</div>
						<div class="actions">
							<ScanControl
								libraryId={library.id}
								libraryName={library.name}
								onfinished={scanFinished}
							/>
							{#if confirming === library.id}
								<div
									class="row"
									role="group"
									aria-label={t('web.libraries.confirmGroup', { name: library.name })}
								>
									<span>{t('web.libraries.confirmQuestion', { name: library.name })}</span>
									<button
										class="btn danger small"
										disabled={deleting}
										onclick={() => remove(library)}
									>
										{t('common.delete')}
									</button>
									<button class="btn secondary small" onclick={() => (confirming = null)}>
										{t('common.cancel')}
									</button>
								</div>
							{:else}
								<div class="row">
									<button class="btn secondary small" onclick={() => startEdit(library)}>
										{t('common.edit')}<span class="visually-hidden"> {library.name}</span>
									</button>
									<button
										class="btn secondary small"
										disabled={library.item_count > 0}
										title={library.item_count > 0 ? t('web.libraries.onlyEmpty') : undefined}
										onclick={() => (confirming = library.id)}
									>
										{t('common.delete')}<span class="visually-hidden"> {library.name}</span>
									</button>
								</div>
							{/if}
						</div>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}

	{#if libraries.length > 0}
		<div class="duplicates">
			<div class="row">
				<button
					class="btn secondary small"
					disabled={linking}
					title={t('web.duplicates.help')}
					onclick={link}
				>
					{linking ? t('web.duplicates.merging') : t('web.duplicates.button')}
				</button>
				<a class="btn secondary small" href={resolve('/admin/duplicates')}>
					{t('web.duplicates.find')}
				</a>
				{#if linkResult}<span class="muted small" role="status">{linkResult}</span>{/if}
			</div>
			{#if linkError}<p class="alert" role="alert">{linkError}</p>{/if}
		</div>
	{/if}

	<form class="add" onsubmit={create}>
		<h3>{t('web.libraries.addHeading')}</h3>
		<div class="fields">
			<label class="field">
				{t('common.name')}
				<input
					required
					maxlength="100"
					placeholder={t('web.libraries.namePlaceholder')}
					bind:value={name}
				/>
			</label>
			<label class="field">
				{t('web.libraries.folder')}
				<input required placeholder="/books" bind:value={root} />
			</label>
			<label class="field">
				{t('web.libraries.contents')}
				<select bind:value={kind}>
					{#each Object.entries(KIND_LABELS) as [value, label] (value)}
						<option {value}>{t(label)}</option>
					{/each}
				</select>
			</label>
		</div>
		<label class="check">
			<input type="checkbox" bind:checked={lookups} />
			{t('web.libraries.lookups')}
		</label>
		<div>
			<button class="btn" type="submit" disabled={creating}>{t('common.addLibraryButton')}</button>
		</div>
		{#if createError}<p class="alert" role="alert">{createError}</p>{/if}
	</form>
</section>

<Quarantine refresh={scans} />
<Trash enabled={libraries.some((l) => l.allow_delete)} refresh={scans} onchanged={load} />

<style>
	h3 {
		margin: 1.25rem 0 0.5rem;
		font-size: 1rem;
	}

	.list {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.list li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem 1.5rem;
		align-items: flex-start;
		justify-content: space-between;
		padding: 0.75rem 0;
	}

	.list li + li {
		border-top: 1px solid var(--border);
	}

	.what {
		min-width: 0;
		flex: 1 1 14rem;
	}

	.actions {
		display: grid;
		gap: 0.6rem;
		justify-items: start;
	}

	.small {
		font-size: 0.85rem;
		overflow-wrap: anywhere;
	}

	.kind {
		margin-left: 0.4rem;
		padding: 0 0.5rem;
		border: 1px solid var(--border);
		border-radius: 999px;
		color: var(--muted);
		font-size: 0.72rem;
		font-weight: 600;
		text-transform: uppercase;
	}

	form {
		display: grid;
		gap: 0.75rem;
	}

	.edit {
		width: 100%;
	}

	.duplicates {
		margin-top: 0.75rem;
	}

	.duplicates .row {
		flex-wrap: wrap;
	}

	.add {
		border-top: 1px solid var(--border);
		margin-top: 0.75rem;
	}

	.check {
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		font-size: 0.9rem;
	}

	.hint {
		display: block;
	}

	.fields {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
		gap: 0.75rem;
	}
</style>
