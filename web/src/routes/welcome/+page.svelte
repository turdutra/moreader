<script lang="ts">
	// The first-login setup (ADR 0025): one screen, shown once per account (`guardRedirect`).
	// Language and theme apply as they are picked; "Continue" saves them all, "Skip" puts them
	// back and only marks the setup as done. The layout then goes on to `?next=`.
	import {
		account,
		finishSetup,
		forgetSetupOriginals,
		keepSetupOriginals,
		restoreSetupOriginals
	} from '../../lib/account.svelte';
	import DictionaryChoices from '../../lib/components/DictionaryChoices.svelte';
	import ThemePicker from '../../lib/components/ThemePicker.svelte';
	import {
		TARGET_LANGUAGES,
		languageName,
		loadTargetLanguage,
		safeStorage,
		saveTargetLanguage
	} from '../../lib/dictionary/language';
	import { LANGUAGES, locale, setLanguage, t, type Locale } from '../../lib/i18n/index.svelte';
	import { session, signOut } from '../../lib/session.svelte';
	import { setThemePreference, theme } from '../../lib/theme.svelte';

	keepSetupOriginals();
	const browser = typeof navigator === 'undefined' ? [] : navigator.languages;

	let target = $state(
		account.settings?.translation_target ?? loadTargetLanguage(safeStorage(), browser)
	);
	let dictionaries = $state([...(account.settings?.dictionaries ?? [])]);
	let busy = $state(false);

	const choices = $derived(
		[...new Set([...TARGET_LANGUAGES, target])].sort((a, b) =>
			languageName(a).localeCompare(languageName(b), locale())
		)
	);

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		saveTargetLanguage(safeStorage(), target);
		const choices = {
			ui_language: locale(),
			appearance: theme.preference,
			translation_target: target,
			dictionaries
		};
		forgetSetupOriginals();
		await finishSetup(choices);
		busy = false;
	}

	async function skip() {
		busy = true;
		restoreSetupOriginals();
		await finishSetup();
		busy = false;
	}

	async function leave() {
		restoreSetupOriginals();
		await signOut();
	}

	function pickLanguage(code: Locale) {
		setLanguage(code);
	}
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('common.setup.title') })}</title>
</svelte:head>

<form class="card" onsubmit={submit}>
	<h1>{t('common.setup.title')}</h1>
	<p class="muted">{t('common.setup.intro')}</p>

	<fieldset>
		<legend>{t('common.appLanguage')}</legend>
		{#each LANGUAGES as language (language.code)}
			<label lang={language.code}>
				<input
					type="radio"
					name="ui-language"
					value={language.code}
					checked={locale() === language.code}
					onchange={() => pickLanguage(language.code)}
				/>
				{language.name}
			</label>
		{/each}
	</fieldset>

	<fieldset>
		<legend>{t('common.appearance')}</legend>
		<ThemePicker onchange={setThemePreference} />
	</fieldset>

	<label class="field">
		{t('common.translateInto')}
		<select bind:value={target}>
			{#each choices as code (code)}
				<option value={code}>{languageName(code)}</option>
			{/each}
		</select>
	</label>

	<DictionaryChoices selected={dictionaries} onchange={(next) => (dictionaries = next)} />

	<div class="buttons">
		<button type="submit" class="btn" disabled={busy}>{t('common.continue')}</button>
		<button type="button" class="btn secondary" disabled={busy} onclick={skip}>
			{t('common.skip')}
		</button>
		<!-- Never disabled: the way out when the server does not answer. -->
		<button type="button" class="btn secondary leave" onclick={leave}>
			{t('web.nav.logOut')}
		</button>
	</div>
	<p class="muted who">{t('web.settings.signedInAs')} <strong>{session.user?.username}</strong></p>
</form>

<style>
	form {
		max-width: 32rem;
		margin: 0 auto;
		display: grid;
		gap: 1.25rem;
	}

	h1,
	p {
		margin: 0;
	}

	fieldset {
		margin: 0;
		padding: 0;
		border: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1.25rem;
	}

	legend {
		padding: 0;
		margin-bottom: 0.35rem;
	}

	fieldset label {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		cursor: pointer;
	}

	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem;
	}

	.leave {
		margin-left: auto;
	}

	.who {
		font-size: 0.8rem;
	}
</style>
