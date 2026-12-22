<script lang="ts">
	// Settings > Reading: the language translations are shown in and the dictionaries wanted on
	// your devices. Saved with the account (ADR 0025).
	import { account, chooseDictionaries, chooseTranslationTarget } from '../account.svelte';
	import { loadTargetLanguage, safeStorage } from '../dictionary/language';
	import { t } from '../i18n/index.svelte';
	import DictionaryChoices from './DictionaryChoices.svelte';
	import TranslateChoice from './TranslateChoice.svelte';

	const browser = typeof navigator === 'undefined' ? [] : navigator.languages;
	let target = $state(loadTargetLanguage(safeStorage(), browser));
</script>

<section class="card">
	<h2>{t('common.readingSettingsHeading')}</h2>
	<TranslateChoice
		value={target}
		onchange={(language) => {
			target = language;
			void chooseTranslationTarget(language);
		}}
	/>
	{#if account.settings}
		<DictionaryChoices
			selected={account.settings.dictionaries}
			onchange={(languages) => void chooseDictionaries(languages)}
		/>
	{/if}
</section>

<style>
	section {
		display: grid;
		gap: 1.25rem;
	}

	h2 {
		margin: 0;
	}
</style>
