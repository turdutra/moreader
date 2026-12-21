<script lang="ts">
	// The fields for what an account may see (ADR 0014): all libraries or a checked few, and the
	// highest age rating. Shared by the access panel of a user and by a new invite (ADR 0021).
	import type { LibraryInfo } from '../api/admin';
	import { t } from '../i18n/index.svelte';
	import { withMaxAge, type AccessForm } from '../organise/access';

	interface Props {
		form: AccessForm;
		/** Keeps the radio buttons of two forms on one page apart. */
		name: string;
		libraries: LibraryInfo[];
		ageRatings: string[];
		onchange?: () => void;
	}

	let { form = $bindable(), name, libraries, ageRatings, onchange }: Props = $props();

	function toggleLibrary(libraryId: number, on: boolean) {
		form.libraryIds = on
			? [...form.libraryIds.filter((l) => l !== libraryId), libraryId]
			: form.libraryIds.filter((l) => l !== libraryId);
		onchange?.();
	}
</script>

<fieldset>
	<legend>{t('common.libraries')}</legend>
	<label class="opt">
		<input
			type="radio"
			name="{name}-libs"
			value="all"
			checked={form.access === 'all'}
			onchange={() => ((form.access = 'all'), onchange?.())}
		/>
		{t('common.allLibraries')}
	</label>
	<label class="opt">
		<input
			type="radio"
			name="{name}-libs"
			value="some"
			checked={form.access === 'some'}
			onchange={() => ((form.access = 'some'), onchange?.())}
		/>
		{t('web.access.onlyThese')}
	</label>
	{#if form.access === 'some'}
		<ul class="libs">
			{#each libraries as lib (lib.id)}
				<li>
					<label class="opt">
						<input
							type="checkbox"
							checked={form.libraryIds.includes(lib.id)}
							onchange={(e) => toggleLibrary(lib.id, e.currentTarget.checked)}
						/>
						{lib.name}
					</label>
				</li>
			{/each}
			{#if libraries.length === 0}<li class="muted">{t('web.access.noLibraries')}</li>{/if}
		</ul>
	{/if}
</fieldset>

<div class="grid">
	<label class="field">
		{t('web.access.highestAge')}
		<select
			value={form.maxAge}
			onchange={(e) => ((form = withMaxAge(form, e.currentTarget.value)), onchange?.())}
		>
			<option value="">{t('common.noLimit')}</option>
			{#each ageRatings as r (r)}
				<option value={r}>{r}</option>
			{/each}
		</select>
	</label>
	<label class="opt unrated">
		<input
			type="checkbox"
			bind:checked={form.allowUnrated}
			disabled={form.maxAge === ''}
			onchange={() => onchange?.()}
		/>
		{t('web.access.allowUnrated')}
	</label>
</div>

<style>
	fieldset {
		display: grid;
		gap: 0.3rem;
		margin: 0;
		padding: 0;
		border: 0;
	}

	legend {
		padding: 0;
		margin-bottom: 0.25rem;
		color: var(--muted);
		font-size: var(--text-sm);
	}

	.opt {
		display: inline-flex;
		gap: 0.5rem;
		align-items: center;
	}

	.libs {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr));
		gap: 0.25rem 1rem;
		margin: 0 0 0 1.5rem;
		padding: 0;
		list-style: none;
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr));
		gap: 0.75rem;
		align-items: end;
	}

	.unrated {
		min-height: 2.4rem;
	}
</style>
