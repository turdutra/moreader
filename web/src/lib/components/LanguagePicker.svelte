<script lang="ts">
	// Settings > Language (i18n/README.md): automatic (the browser's languages) or one of ours.
	// Saved with the account (ADR 0025) and in this browser.
	import { chooseLanguage } from '../account.svelte';
	import { LANGUAGES, languageChoice, t } from '../i18n/index.svelte';
	import { isLocale } from '../i18n/format';
</script>

<label class="field">
	{t('common.language')}
	<select
		value={languageChoice() ?? ''}
		onchange={(e) => chooseLanguage(isLocale(e.currentTarget.value) ? e.currentTarget.value : null)}
	>
		<option value="">{t('web.language.auto')}</option>
		{#each LANGUAGES as language (language.code)}
			<option value={language.code} lang={language.code}>{language.name}</option>
		{/each}
	</select>
</label>
