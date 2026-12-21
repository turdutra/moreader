<script lang="ts">
	// Settings > Reading: the language translations are shown in. Saved on this device.
	import {
		TARGET_LANGUAGES,
		languageName,
		loadTargetLanguage,
		safeStorage,
		saveTargetLanguage
	} from '../dictionary/language';

	const browser = typeof navigator === 'undefined' ? [] : navigator.languages;
	let target = $state(loadTargetLanguage(safeStorage(), browser));
	const choices = $derived(
		[...new Set([...TARGET_LANGUAGES, target])].sort((a, b) =>
			languageName(a).localeCompare(languageName(b))
		)
	);
</script>

<section class="card">
	<h2>Reading</h2>
	<label class="field">
		Translate into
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
		<span class="hint">
			Used when you select words in a book. Your browser's language is the default. Saved on this
			device only.
		</span>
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
