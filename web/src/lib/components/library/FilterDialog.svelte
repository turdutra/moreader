<script lang="ts">
	// What the Filter button opens (ADR 0023 and 0036): one list of groups, the saved filters on
	// top, with Apply, Clear, Make default and "Save this filter". Nothing changes until one of them,
	// or a saved filter, is pressed.
	import { untrack } from 'svelte';
	import type { LibrarySummary } from '../../api/libraries';
	import type { CollectionInfo } from '../../api/organise';
	import { errorMessage } from '../../format';
	import { t } from '../../i18n/index.svelte';
	import type { Choices } from '../../library/facets';
	import {
		beyondDefault,
		emptyFilters,
		filtersFromJson,
		FORMATS,
		nothingToKeep,
		STATUSES,
		type LibraryFilters
	} from '../../library/filters';
	import { byName, FEW, folded } from '../../library/fold';
	import { genreName } from '../../library/genres';
	import { languageName, statusName } from '../../library/labels';
	import {
		knownShelves,
		namesGoneShelf,
		savedFiltersOf,
		shelvesOf,
		type Shelf
	} from '../../library/shelves';
	import type { Uses } from '../../library/uses';
	import { formatName } from '../../organise/filter';
	import FilterBuilder, { type BuilderState } from '../FilterBuilder.svelte';
	import Menu from '../Menu.svelte';
	import Modal from '../Modal.svelte';
	import FilterGroup from './FilterGroup.svelte';
	import ManageShelvesDialog from './ManageShelvesDialog.svelte';
	import Pill from './Pill.svelte';

	/** How many tags an open group lists; the rest are found by name. */
	const MANY_TAGS = 12;
	const TAG_DELAY_MS = 300;

	interface Props {
		initial: LibraryFilters;
		libraries: LibrarySummary[];
		/** The counts of the choices. */
		choices: Choices;
		/** My folders and the ones shared with me: shelves and saved filters come from here. */
		folders: CollectionInfo[];
		shelfUses?: Uses;
		genreUses?: Uses;
		ageRatings: string[];
		/** For those who may identify books: how many need review. Null hides the choice. */
		toReview: number | null;
		/** The choices changed: the counts can follow. */
		onchange?: (filters: LibraryFilters) => void;
		/** The tags that contain `text`, under these choices. */
		findTags?: (filters: LibraryFilters, text: string) => Promise<Choices['tags']>;
		/** Only the default is being chosen (the settings page): no Apply, no conditions. */
		defaultOnly?: boolean;
		onapply?: (filters: LibraryFilters) => void;
		ondefault: (filters: LibraryFilters) => void;
		onsave?: (filters: LibraryFilters) => void;
		onclose: () => void;
	}

	let {
		initial,
		libraries,
		choices,
		folders,
		shelfUses = {},
		genreUses = {},
		ageRatings,
		toReview,
		onchange,
		findTags,
		defaultOnly = false,
		onapply,
		ondefault,
		onsave,
		onclose
	}: Props = $props();

	let draft = $state<LibraryFilters>(untrack(() => structuredClone($state.snapshot(initial))));
	let builder = $state<BuilderState>({ json: null, valid: true, matches: null });
	/** The builder only says what it holds once it is mounted (the section was opened). */
	let builderUsed = $state(untrack(() => initial.custom !== null));
	/** "More conditions" is unfolded. */
	let unfolded = $state(untrack(() => initial.custom !== null));
	/** Grows to mount an empty builder after "Clear". */
	let builderKey = $state(0);
	/** The folded groups that are open. */
	let open = $state({
		shelves: false,
		genres: false,
		tags: false,
		languages: false,
		places: false
	});
	let managing = $state<'folder' | 'smart' | null>(null);

	const custom = $derived(
		builderUsed ? (builder.json === null ? null : JSON.stringify(builder.json)) : draft.custom
	);
	const chosen = $derived<LibraryFilters>({ ...draft, custom });
	const valid = $derived(!builderUsed || builder.valid);
	/** There is something a saved filter can hold ("Show hidden" is not part of one). */
	const savable = $derived(
		valid &&
			(chosen.needsReview ||
				chosen.custom !== null ||
				chosen.formats.length +
					chosen.shelves.length +
					chosen.genres.length +
					chosen.tags.length +
					chosen.statuses.length +
					chosen.libraries.length +
					chosen.languages.length >
					0)
	);

	/** Ticked now, or when the dialog opened: these stay in view in a folded group. */
	function kept<T>(now: readonly T[], before: readonly T[]): T[] {
		return [...new Set([...before, ...now])];
	}

	const saved = $derived(defaultOnly ? [] : savedFiltersOf(folders));

	/** The saved filter that was tapped and names a shelf that is gone. */
	let broken = $state<number | null>(null);
	const brokenEntry = $derived(saved.find((s) => s.id === broken));
	const filterOf = (id: number) => folders.find((f) => f.id === id)?.filter;

	function applySaved(entry: Shelf) {
		const filter = filterOf(entry.id);
		if (namesGoneShelf(filter, folders)) broken = entry.id;
		else onapply?.(filtersFromJson(filter));
	}

	/** What is left of it, in the dialog: to change and apply or save by the reader's own choice. */
	function editBroken(id: number) {
		draft = knownShelves(filtersFromJson(filterOf(id)), folders);
		builderUsed = unfolded = draft.custom !== null;
		builder = { json: null, valid: true, matches: null };
		builderKey += 1;
		broken = null;
	}

	const shelfRows = $derived(
		shelvesOf(folders).map((s) => ({ key: s.id, name: s.name, count: choices.shelves[s.id] ?? 0 }))
	);
	const shownShelves = $derived(
		open.shelves ? shelfRows : folded(shelfRows, shelfUses, kept(draft.shelves, initial.shelves))
	);

	/** Chosen ones stay listed even when no book has them any more. */
	const genreRows = $derived(
		[
			...choices.genres,
			...draft.genres
				.filter((g) => !choices.genres.some((row) => row.slug === g))
				.map((slug) => ({ slug, count: 0 }))
		].map((g) => ({ key: g.slug, name: genreName(g.slug), count: g.count }))
	);
	const shownGenres = $derived(
		open.genres
			? byName(genreRows)
			: folded(genreRows, genreUses, kept(draft.genres, initial.genres))
	);

	// Tags: the ones of most books, or those found by name.
	let tagText = $state('');
	let found = $state<Choices['tags'] | null>(null);
	let tagError = $state<string | null>(null);
	let timer: ReturnType<typeof setTimeout> | undefined;
	let asked = 0;

	function searchTags() {
		clearTimeout(timer);
		const mine = ++asked;
		const text = tagText.trim();
		tagError = null;
		if (text === '' || !findTags) {
			found = null;
			return;
		}
		timer = setTimeout(async () => {
			try {
				const rows = await findTags($state.snapshot(chosen), text);
				if (mine === asked) found = rows;
			} catch (e) {
				if (mine === asked) tagError = errorMessage(e);
			}
		}, TAG_DELAY_MS);
	}
	$effect(() => () => clearTimeout(timer));

	const sameTag = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
	const tagCount = (tag: string) =>
		(found ?? choices.tags).find((row) => sameTag(row.tag, tag))?.count;
	const listedTags = $derived.by(() => {
		const ticked = kept(draft.tags, initial.tags);
		if (!open.tags) return ticked;
		const rows = (found ?? choices.tags).slice(0, MANY_TAGS).map((r) => r.tag);
		return [...ticked, ...rows.filter((tag) => !ticked.some((x) => sameTag(x, tag)))];
	});

	const languageRows = $derived([...new Set([...choices.languages, ...draft.languages])]);
	const shownLanguages = $derived(
		open.languages ? languageRows : kept(draft.languages, initial.languages)
	);

	/** Libraries unticked in Settings are not offered, unless one is (or was) chosen here. */
	const libraryRows = $derived(
		libraries.filter(
			(l) => !l.hidden || draft.libraries.includes(l.id) || initial.libraries.includes(l.id)
		)
	);
	const shownLibraries = $derived(
		open.places
			? libraryRows
			: libraryRows.filter((l) => kept(draft.libraries, initial.libraries).includes(l.id))
	);

	$effect(() => {
		const current = $state.snapshot(chosen);
		untrack(() => onchange?.(current));
	});

	function toggle<T>(list: T[], value: T, on: boolean): T[] {
		return on ? [...list, value] : list.filter((v) => v !== value);
	}

	function clear() {
		draft = emptyFilters();
		builderUsed = false;
		builder = { json: null, valid: true, matches: null };
		builderKey += 1;
	}

	const fold = (isOpen: boolean, closed: string) => (isOpen ? t('common.less') : closed);

	const moreSections = $derived([
		{
			id: 'more',
			items: [
				{
					id: 'default',
					label: t('web.library.makeDefault'),
					disabled: !valid || nothingToKeep(chosen)
				},
				{ id: 'save', label: t('common.saveThisFilter'), disabled: !savable }
			]
		}
	]);
</script>

<Modal title={t('common.filters')} {onclose} sheet>
	<div class="groups">
		{#if saved.length > 0}
			<FilterGroup
				title={t('common.savedFilters')}
				editLabel={t('web.filter.editSaved')}
				onedit={() => (managing = 'smart')}
			>
				{#each saved as entry (entry.id)}
					<button class="saved" type="button" onclick={() => applySaved(entry)}>
						{entry.name}
					</button>
				{/each}
				{#if brokenEntry}
					<div class="gone">
						<p role="alert">{t('common.savedFilterShelfGone', { name: brokenEntry.name })}</p>
						<button
							class="btn secondary small"
							type="button"
							onclick={() => editBroken(brokenEntry.id)}
						>
							{t('common.edit')}
						</button>
						<button class="btn secondary small" type="button" onclick={() => (managing = 'smart')}>
							{t('common.delete')}
						</button>
					</div>
				{/if}
			</FilterGroup>
		{/if}
		{#if shelfRows.length > 0}
			<FilterGroup
				title={t('common.shelves')}
				open={open.shelves}
				toggle={shelfRows.length > FEW && (open.shelves || shownShelves.length < shelfRows.length)
					? fold(
							open.shelves,
							t('common.moreCount', { count: shelfRows.length - shownShelves.length })
						)
					: null}
				ontoggle={() => (open.shelves = !open.shelves)}
				editLabel={t('web.filter.editShelves')}
				onedit={defaultOnly ? undefined : () => (managing = 'folder')}
			>
				{#each shownShelves as row (row.key)}
					<Pill
						label={row.name}
						checked={draft.shelves.includes(row.key)}
						onchange={(on) => (draft.shelves = toggle(draft.shelves, row.key, on))}
					/>
				{/each}
			</FilterGroup>
		{/if}
		<FilterGroup title={t('common.status')}>
			{#each STATUSES as status (status)}
				<Pill
					label={statusName(status)}
					checked={draft.statuses.includes(status)}
					onchange={(on) => (draft.statuses = toggle(draft.statuses, status, on))}
				/>
			{/each}
		</FilterGroup>
		<FilterGroup title={t('common.format')}>
			{#each FORMATS as format (format)}
				<Pill
					label={formatName(format)}
					checked={draft.formats.includes(format)}
					onchange={(on) => (draft.formats = toggle(draft.formats, format, on))}
				/>
			{/each}
		</FilterGroup>
		{#if genreRows.length > 0}
			<FilterGroup
				title={t('common.genre')}
				open={open.genres}
				toggle={genreRows.length > FEW && (open.genres || shownGenres.length < genreRows.length)
					? fold(open.genres, t('common.more'))
					: null}
				ontoggle={() => (open.genres = !open.genres)}
			>
				{#each shownGenres as row (row.key)}
					<Pill
						label={row.name}
						count={row.count}
						checked={draft.genres.includes(row.key)}
						onchange={(on) => (draft.genres = toggle(draft.genres, row.key, on))}
					/>
				{/each}
			</FilterGroup>
		{/if}
		{#if choices.tags.length > 0 || draft.tags.length > 0}
			<FilterGroup
				title={t('common.tags')}
				open={open.tags}
				toggle={fold(open.tags, t('common.choose'))}
				ontoggle={() => (open.tags = !open.tags)}
			>
				{#if open.tags && findTags}
					<input
						class="find"
						type="search"
						aria-label={t('common.findTag')}
						placeholder={t('common.findTag')}
						maxlength="60"
						bind:value={tagText}
						oninput={searchTags}
					/>
				{/if}
				{#each listedTags as tag (tag)}
					<Pill
						label={tag}
						count={open.tags ? tagCount(tag) : undefined}
						checked={draft.tags.includes(tag)}
						onchange={(on) => (draft.tags = toggle(draft.tags, tag, on))}
					/>
				{/each}
				{#if open.tags && found?.length === 0}
					<span class="muted" role="status">{t('common.noTagFound')}</span>
				{/if}
				{#if tagError}<p class="alert" role="alert">{tagError}</p>{/if}
			</FilterGroup>
		{/if}
		{#if languageRows.length > 0}
			<FilterGroup
				title={t('common.language')}
				open={open.languages}
				toggle={open.languages || shownLanguages.length < languageRows.length
					? fold(open.languages, t('common.choose'))
					: null}
				ontoggle={() => (open.languages = !open.languages)}
			>
				{#each shownLanguages as code (code)}
					<Pill
						label={languageName(code)}
						checked={draft.languages.includes(code)}
						onchange={(on) => (draft.languages = toggle(draft.languages, code, on))}
					/>
				{/each}
			</FilterGroup>
		{/if}
		{#if libraryRows.length > 1 || draft.libraries.length > 0}
			<FilterGroup
				title={t('common.location')}
				open={open.places}
				toggle={open.places || shownLibraries.length < libraryRows.length
					? fold(open.places, t('common.choose'))
					: null}
				ontoggle={() => (open.places = !open.places)}
			>
				{#each shownLibraries as library (library.id)}
					<Pill
						label={library.name}
						count={library.work_count}
						checked={draft.libraries.includes(library.id)}
						onchange={(on) => (draft.libraries = toggle(draft.libraries, library.id, on))}
					/>
				{/each}
			</FilterGroup>
		{/if}
	</div>

	<div class="switches">
		<label class="check">
			<input type="checkbox" bind:checked={draft.showHidden} />
			{t('common.showHidden')}
		</label>
		{#if toReview !== null}
			<label class="check">
				<input type="checkbox" bind:checked={draft.needsReview} />
				{t('web.library.needsReviewCount', { count: toReview })}
			</label>
		{/if}
	</div>

	{#if !defaultOnly}
		<details
			open={unfolded}
			ontoggle={(e) => {
				unfolded = e.currentTarget.open;
				builderUsed ||= unfolded;
			}}
		>
			<summary>{t('web.library.moreConditions')}</summary>
			{#if builderUsed}
				{#key builderKey}
					<FilterBuilder
						initial={draft.custom ? (JSON.parse(draft.custom) as unknown) : null}
						{libraries}
						{ageRatings}
						onstate={(s) => (builder = s)}
					/>
				{/key}
			{/if}
		</details>
	{/if}

	<div class="actions">
		{#if beyondDefault(chosen)}
			<p class="help muted">{t('web.library.notInDefault')}</p>
		{/if}
		{#if defaultOnly}
			<button
				class="btn"
				type="button"
				disabled={!valid || nothingToKeep(chosen)}
				onclick={() => ondefault(chosen)}
			>
				{t('web.library.makeDefault')}
			</button>
		{:else}
			<button class="btn" type="button" disabled={!valid} onclick={() => onapply?.(chosen)}>
				{t('common.apply')}
			</button>
		{/if}
		<button class="btn secondary" type="button" onclick={clear}>{t('common.clear')}</button>
		{#if !defaultOnly}
			<span class="last">
				<Menu
					label={t('common.moreActions')}
					sections={moreSections}
					onselect={(id) => (id === 'default' ? ondefault(chosen) : onsave?.(chosen))}
					end
					up
				>
					{#snippet icon()}<span aria-hidden="true">⋮</span>{/snippet}
				</Menu>
			</span>
		{/if}
	</div>
</Modal>

{#if managing}
	<ManageShelvesDialog
		kind={managing}
		onclose={() => (managing = null)}
		ondeleted={(gone) => (draft.shelves = draft.shelves.filter((id) => id !== gone))}
	/>
{/if}

<style>
	.saved {
		padding: 0.3rem 0.8rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		background: none;
		color: var(--text);
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
		cursor: pointer;
	}

	.saved:hover {
		background: var(--accent-soft);
	}

	.gone {
		display: flex;
		flex: 1 0 100%;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
	}

	.gone p {
		flex: 1 0 100%;
		margin: 0;
		color: var(--warning);
		font-size: var(--text-sm);
	}

	.find {
		flex: 1 0 100%;
	}

	.switches {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1.25rem;
	}

	.check {
		display: flex;
		gap: 0.4rem;
		align-items: center;
	}

	summary {
		cursor: pointer;
		font-size: var(--text-sm);
		margin-bottom: 0.5rem;
	}

	.help {
		flex: 1 0 100%;
		margin: 0;
		font-size: var(--text-xs);
	}

	.actions {
		position: sticky;
		bottom: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		padding: 0.6rem 0;
		background: var(--surface-raised);
	}

	.last {
		display: inline-flex;
		margin-left: auto;
	}
</style>
