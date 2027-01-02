<script lang="ts">
	// Settings > Reading: the language translations are shown in and the dictionaries wanted on
	// your devices. Saved with the account (ADR 0025).
	import {
		account,
		chooseDictionaries,
		chooseKeepWords,
		chooseTranslationTarget
	} from '../account.svelte';
	import { session } from '../session.svelte';
	import { loadTargetLanguage, safeStorage } from '../dictionary/language';
	import { t } from '../i18n/index.svelte';
	import { browserStorage, setShowTimeLeft, showTimeLeft } from '../reading/pace';
	import DictionaryChoices from './DictionaryChoices.svelte';
	import TranslateChoice from './TranslateChoice.svelte';

	const browser = typeof navigator === 'undefined' ? [] : navigator.languages;
	let target = $state(loadTargetLanguage(safeStorage(), browser));
	let timeLeft = $state(showTimeLeft(browserStorage()));
</script>

<section class="card">
	<h2>{t('common.readingSettingsHeading')}</h2>
	<label class="check">
		<input
			type="checkbox"
			checked={timeLeft}
			onchange={(e) => {
				timeLeft = e.currentTarget.checked;
				setShowTimeLeft(browserStorage(), timeLeft);
			}}
		/>
		<span>
			{t('common.showTimeLeft')}
			<span class="muted hint">{t('common.showTimeLeftHint')}</span>
		</span>
	</label>
	<TranslateChoice
		value={target}
		onchange={(language) => {
			target = language;
			void chooseTranslationTarget(language);
		}}
	/>
	{#if account.settings && session.info?.features?.words}
		<label class="check">
			<input
				type="checkbox"
				checked={account.settings.keep_words !== false}
				onchange={(e) => void chooseKeepWords(e.currentTarget.checked)}
			/>
			<span>
				{t('common.keepWords')}
				<span class="muted hint">{t('common.keepWordsHelp')}</span>
			</span>
		</label>
	{/if}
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

	.check {
		display: flex;
		gap: 0.5rem;
		align-items: start;
	}

	.hint {
		display: block;
		font-size: var(--text-sm);
	}
</style>
