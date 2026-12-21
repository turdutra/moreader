<script lang="ts">
	// Settings > Reading: the language translations are shown in. Saved on this device.
	import {
		TARGET_LANGUAGES,
		languageName,
		loadTargetLanguage,
		safeStorage,
		saveTargetLanguage
	} from '../dictionary/language';
	import { locale, t } from '../i18n/index.svelte';

	const browser = typeof navigator === 'undefined' ? [] : navigator.languages;
	let target = $state(loadTargetLanguage(safeStorage(), browser));
	const choices = $derived(
		[...new Set([...TARGET_LANGUAGES, target])].sort((a, b) =>
			languageName(a).localeCompare(languageName(b), locale())
		)
	);
</script>

<section class="card">
	<h2>{t('common.readingSettingsHeading')}</h2>
	<label class="field">
		{t('common.translateInto')}
		<select
			value={target}
			onchange={(e) => {
				target = e.currentTarget.value;
				saveTargetLanguage(safeStorage(), target);
			}}
		>
			{#each choices as code (code)}
				<option value={code}>{languageName(code)}</option>
			{/each}
		</select>
		<span class="hint">{t('web.settings.translateHelp')}</span>
	</label>
</section>

<style>
	label {
		max-width: 24rem;
	}

	.hint {
		font-size: 0.8rem;
	}
</style>
