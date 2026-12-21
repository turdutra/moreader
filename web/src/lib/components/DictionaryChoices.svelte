<script lang="ts">
	// The dictionaries an account wants on its devices (ADR 0025), among those the server has. The
	// web client downloads none of them: its reader asks the server.
	import { onMount } from 'svelte';
	import { listInstalledDictionaries } from '../api/dictionaries';
	import { languageName } from '../dictionary/language';
	import { t } from '../i18n/index.svelte';

	interface Props {
		selected: string[];
		onchange: (languages: string[]) => void;
	}

	let { selected, onchange }: Props = $props();

	/** Null until the server answered. */
	let installed = $state<string[] | null>(null);

	onMount(async () => {
		try {
			installed = (await listInstalledDictionaries()).map((d) => d.lang);
		} catch {
			installed = []; // no list: what is already chosen can still be unticked
		}
	});

	// A chosen language the server no longer has stays listed, so that it can be unticked.
	const rows = $derived([...new Set([...(installed ?? []), ...selected])].sort());

	function toggle(language: string, on: boolean) {
		onchange(on ? [...selected, language] : selected.filter((l) => l !== language));
	}
</script>

<fieldset>
	<legend>{t('common.dictionaries')}</legend>
	<p class="muted hint">{t('web.welcome.dictionariesHint')}</p>
	{#if installed !== null && rows.length === 0}
		<p class="muted">{t('web.welcome.noDictionaries')}</p>
	{/if}
	{#each rows as language (language)}
		<label>
			<input
				type="checkbox"
				checked={selected.includes(language)}
				onchange={(e) => toggle(language, e.currentTarget.checked)}
			/>
			{installed === null || installed.includes(language)
				? languageName(language)
				: t('web.welcome.notInstalled', { language: languageName(language) })}
		</label>
	{/each}
</fieldset>

<style>
	fieldset {
		margin: 0;
		padding: 0;
		border: 0;
		display: grid;
		gap: 0.35rem;
	}

	legend {
		padding: 0;
		margin-bottom: 0.35rem;
	}

	label {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		cursor: pointer;
	}

	p {
		margin: 0;
	}

	.hint {
		font-size: 0.8rem;
	}
</style>
