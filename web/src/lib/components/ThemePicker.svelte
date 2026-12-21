<script lang="ts">
	import { t, type MessageKey } from '../i18n/index.svelte';
	import { THEME_PREFERENCES, type ThemePreference } from '../theme';
	import { chooseAppearance } from '../account.svelte';
	import { theme } from '../theme.svelte';

	// Settings saves the choice to the account; the first-login setup only previews it until the
	// screen is confirmed.
	let { onchange = chooseAppearance }: { onchange?: (preference: ThemePreference) => unknown } =
		$props();

	const labels = {
		system: 'common.themeSystem',
		light: 'common.themeLight',
		dark: 'common.themeDark'
	} as const satisfies Record<ThemePreference, MessageKey>;
</script>

<fieldset class="picker">
	<legend class="visually-hidden">{t('web.settings.colourTheme')}</legend>
	{#each THEME_PREFERENCES as value (value)}
		<label class={{ selected: theme.preference === value }}>
			<input
				type="radio"
				name="theme"
				{value}
				checked={theme.preference === value}
				onchange={() => onchange(value)}
			/>
			{t(labels[value])}
		</label>
	{/each}
</fieldset>

<style>
	.picker {
		display: inline-flex;
		margin: 0;
		padding: 0;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-sm);
		overflow: hidden;
	}

	label {
		position: relative;
		padding: 0.45rem 1rem;
		cursor: pointer;
		color: var(--text);
	}

	label + label {
		border-left: 1px solid var(--border-strong);
	}

	label:hover {
		background: var(--accent-soft);
	}

	label.selected {
		background: var(--accent);
		color: var(--accent-text);
		font-weight: var(--weight-bold);
	}

	/* The radio itself is hidden; the label is the control and shows the focus ring. */
	input {
		position: absolute;
		opacity: 0;
		inset: 0;
		margin: 0;
		cursor: pointer;
	}

	label:has(input:focus-visible) {
		outline: 2px solid var(--focus);
		outline-offset: -3px;
	}

	label.selected:has(input:focus-visible) {
		outline-color: var(--accent-text);
	}
</style>
