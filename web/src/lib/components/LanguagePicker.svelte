<script lang="ts">
	// Settings > Language (i18n/README.md): automatic (the browser's languages) or one of ours.
	// Saved in this browser.
	import { LANGUAGES, languageChoice, setLanguage, t } from '../i18n/index.svelte';
	import { isLocale } from '../i18n/format';
</script>

<label class="field">
	{t('common.language')}
	<select
		value={languageChoice() ?? ''}
		onchange={(e) => setLanguage(isLocale(e.currentTarget.value) ? e.currentTarget.value : null)}
	>
		<option value="">{t('web.language.auto')}</option>
		{#each LANGUAGES as language (language.code)}
			<option value={language.code} lang={language.code}>{language.name}</option>
		{/each}
	</select>
</label>
