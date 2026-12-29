<script lang="ts">
	// What the Filter button opens (ADR 0023, amendment): groups of choices, with Apply, Make
	// default and Clear. Nothing changes until one of the buttons is pressed.
	import { untrack } from 'svelte';
	import type { LibrarySummary } from '../../api/libraries';
	import { t } from '../../i18n/index.svelte';
	import {
		beyondDefault,
		emptyFilters,
		FIRST_GENRES,
		firstGenres,
		FORMATS,
		nothingToKeep,
		STATUSES,
		type LibraryFilters
	} from '../../library/filters';
	import { genreName } from '../../library/genres';
	import { languageName, statusName } from '../../library/labels';
	import { kindName } from '../../organise/filter';
	import FilterBuilder, { type BuilderState } from '../FilterBuilder.svelte';
	import Modal from '../Modal.svelte';

	interface Props {
		initial: LibraryFilters;
		libraries: LibrarySummary[];
		/** The genres in use, with how many books each has. */
		genres: { slug: string; count: number }[];
		languages: string[];
		ageRatings: string[];
		/** For those who may identify books: how many need review. Null hides the choice. */
		toReview: number | null;
		/** The choices changed: the counts can follow. */
		onchange?: (filters: LibraryFilters) => void;
		/** Only the default is being chosen (the settings page): no Apply, no conditions. */
		defaultOnly?: boolean;
		onapply?: (filters: LibraryFilters) => void;
		ondefault: (filters: LibraryFilters) => void;
		onsmart?: (filters: LibraryFilters) => void;
		onclose: () => void;
	}

	let {
		initial,
		libraries,
		genres,
		languages,
		ageRatings,
		toReview,
		onchange,
		defaultOnly = false,
		onapply,
		ondefault,
		onsmart,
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

	const custom = $derived(
		builderUsed ? (builder.json === null ? null : JSON.stringify(builder.json)) : draft.custom
	);
	const chosen = $derived<LibraryFilters>({ ...draft, custom });
	const valid = $derived(!builderUsed || builder.valid);
	const hasSmart = $derived(valid && !isOnlyHidden(chosen));

	function isOnlyHidden(f: LibraryFilters): boolean {
		return (
			f.formats.length +
				f.genres.length +
				f.tags.length +
				f.statuses.length +
				f.libraries.length +
				f.languages.length ===
				0 &&
			!f.needsReview &&
			f.custom === null
		);
	}

	/** Libraries unticked in Settings are not offered, unless one is (or was) chosen here. */
	const libraryRows = $derived(
		libraries.filter(
			(l) => !l.hidden || draft.libraries.includes(l.id) || initial.libraries.includes(l.id)
		)
	);

	/** Chosen ones stay listed even when no book has them any more. */
	const genreRows = $derived([
		...genres,
		...draft.genres
			.filter((g) => !genres.some((row) => row.slug === g))
			.map((slug) => ({ slug, count: 0 }))
	]);
	/** Every genre is listed, not only the first ones. */
	let allGenres = $state(false);
	const shownGenres = $derived(
		allGenres
			? [...genreRows].sort((a, b) => genreName(a.slug).localeCompare(genreName(b.slug)))
			: firstGenres(genreRows, [...initial.genres, ...draft.genres])
	);
	const languageRows = $derived([...new Set([...languages, ...draft.languages])]);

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
</script>

{#snippet choice(checked: boolean, label: string, set: (on: boolean) => void)}
	<label class="check">
		<input type="checkbox" {checked} onchange={(e) => set(e.currentTarget.checked)} />
		{label}
	</label>
{/snippet}

<Modal title={t('common.filters')} {onclose} sheet>
	<div class="groups">
		<!-- What changes most often first, what is set once last (ADR 0023, amendment of 2026-12-29). -->
		<fieldset>
			<legend>{t('web.filter.fieldReadStatus')}</legend>
			{#each STATUSES as status (status)}
				{@render choice(draft.statuses.includes(status), statusName(status), (on) => {
					draft.statuses = toggle(draft.statuses, status, on);
				})}
			{/each}
		</fieldset>
		<fieldset>
			<legend>{t('common.format')}</legend>
			{#each FORMATS as format (format)}
				{@render choice(draft.formats.includes(format), kindName(format), (on) => {
					draft.formats = toggle(draft.formats, format, on);
				})}
			{/each}
		</fieldset>
		{#if genreRows.length > 0}
			<fieldset>
				<legend>{t('web.filter.fieldGenre')}</legend>
				{#each shownGenres as row (row.slug)}
					{@render choice(
						draft.genres.includes(row.slug),
						`${genreName(row.slug)} (${row.count})`,
						(on) => (draft.genres = toggle(draft.genres, row.slug, on))
					)}
				{/each}
				{#if genreRows.length > FIRST_GENRES}
					<button class="link" type="button" onclick={() => (allGenres = !allGenres)}>
						{t(allGenres ? 'common.showLess' : 'common.showAll')}
					</button>
				{/if}
			</fieldset>
		{/if}
		{#if draft.tags.length > 0}
			<fieldset>
				<legend>{t('web.filter.fieldTag')}</legend>
				{#each draft.tags as tag (tag)}
					{@render choice(true, tag, (on) => (draft.tags = toggle(draft.tags, tag, on)))}
				{/each}
			</fieldset>
		{/if}
		{#if languageRows.length > 0}
			<fieldset>
				<legend>{t('common.language')}</legend>
				{#each languageRows as code (code)}
					{@render choice(draft.languages.includes(code), languageName(code), (on) => {
						draft.languages = toggle(draft.languages, code, on);
					})}
				{/each}
			</fieldset>
		{/if}
		{#if libraryRows.length > 1 || draft.libraries.length > 0}
			<fieldset>
				<legend>{t('common.library')}</legend>
				{#each libraryRows as library (library.id)}
					{@render choice(
						draft.libraries.includes(library.id),
						`${library.name} (${library.work_count})`,
						(on) => (draft.libraries = toggle(draft.libraries, library.id, on))
					)}
				{/each}
			</fieldset>
		{/if}
		<fieldset>
			<legend>{t('web.library.viewOptions')}</legend>
			{@render choice(draft.showHidden, t('common.showHidden'), (on) => (draft.showHidden = on))}
			{#if toReview !== null}
				{@render choice(
					draft.needsReview,
					t('web.library.needsReviewCount', { count: toReview }),
					(on) => (draft.needsReview = on)
				)}
			{/if}
		</fieldset>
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

	<div class="help muted">
		{#if !defaultOnly}<p>{t('web.library.helpClear')}</p>{/if}
		<p>{t('web.library.helpDefault')}</p>
	</div>

	<div class="actions">
		{#if !defaultOnly}
			<button class="btn" type="button" disabled={!valid} onclick={() => onapply?.(chosen)}>
				{t('common.apply')}
			</button>
		{/if}
		<button
			class="btn secondary"
			type="button"
			disabled={!valid || nothingToKeep(chosen)}
			aria-describedby={beyondDefault(chosen) ? 'not-in-default' : undefined}
			onclick={() => ondefault(chosen)}
		>
			{t('web.library.makeDefault')}
		</button>
		{#if beyondDefault(chosen)}
			<span class="help muted" id="not-in-default">{t('web.library.notInDefault')}</span>
		{/if}
		<button class="btn secondary" type="button" onclick={clear}>{t('common.clear')}</button>
		{#if !defaultOnly}
			<button
				class="btn secondary"
				type="button"
				disabled={!hasSmart}
				onclick={() => onsmart?.(chosen)}
			>
				{t('common.saveSmartFolder')}
			</button>
		{/if}
	</div>
</Modal>

<style>
	.groups {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 12rem), 1fr));
		gap: 0.75rem;
		align-items: start;
	}

	fieldset {
		display: grid;
		gap: 0.35rem;
		max-height: 14rem;
		overflow-y: auto;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}

	legend {
		font-size: var(--text-sm);
		color: var(--muted);
		padding: 0 0.35rem;
	}

	.check {
		display: flex;
		gap: 0.4rem;
		align-items: center;
		overflow-wrap: anywhere;
	}

	.link {
		justify-self: start;
		padding: 0;
		border: 0;
		background: none;
		color: var(--accent);
		font: inherit;
		font-size: var(--text-sm);
		cursor: pointer;
	}

	summary {
		cursor: pointer;
		font-size: var(--text-sm);
		margin-bottom: 0.5rem;
	}

	.help {
		font-size: var(--text-xs);
	}

	.help p {
		margin: 0;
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
</style>
