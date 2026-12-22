<script lang="ts">
	// "Translate sentences": the language a selection is translated into, at first login and in
	// Settings.
	import { TARGET_LANGUAGES, languageName } from '../dictionary/language';
	import { locale, t } from '../i18n/index.svelte';

	interface Props {
		value: string;
		onchange: (language: string) => void;
	}

	let { value, onchange }: Props = $props();

	const choices = $derived(
		[...new Set([...TARGET_LANGUAGES, value])].sort((a, b) =>
			languageName(a).localeCompare(languageName(b), locale())
		)
	);
</script>

<fieldset>
	<legend>{t('common.setup.translateTitle')}</legend>
	<p class="muted hint">{t('common.setup.translateHint')}</p>
	<label class="field">
		{t('common.translateInto')}
		<select {value} onchange={(e) => onchange(e.currentTarget.value)}>
			{#each choices as code (code)}
				<option value={code}>{languageName(code)}</option>
			{/each}
		</select>
	</label>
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
		max-width: 24rem;
	}

	p {
		margin: 0;
	}

	.hint {
		font-size: 0.8rem;
	}
</style>
