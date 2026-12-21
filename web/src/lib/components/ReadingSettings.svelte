<script lang="ts">
	// Settings > Reading: the language translations are shown in and the dictionaries wanted on
	// your devices. Saved with the account (ADR 0025).
	import { account, chooseDictionaries, chooseTranslationTarget } from '../account.svelte';
	import {
		TARGET_LANGUAGES,
		languageName,
		loadTargetLanguage,
		safeStorage
	} from '../dictionary/language';
	import { locale, t } from '../i18n/index.svelte';
	import DictionaryChoices from './DictionaryChoices.svelte';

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
				void chooseTranslationTarget(target);
			}}
		>
			{#each choices as code (code)}
				<option value={code}>{languageName(code)}</option>
			{/each}
		</select>
		<span class="hint">{t('web.settings.translateHelp')}</span>
	</label>
	{#if account.settings}
		<DictionaryChoices
			selected={account.settings.dictionaries}
			onchange={(languages) => void chooseDictionaries(languages)}
		/>
	{/if}
</section>

<style>
	label {
		max-width: 24rem;
	}

	.hint {
		font-size: 0.8rem;
	}
</style>
