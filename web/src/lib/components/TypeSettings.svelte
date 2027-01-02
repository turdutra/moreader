<script lang="ts">
	// The type of the ebook reader (ADR 0039 slice 7): the font (the book's, ours, one's own),
	// "Justified" and "Only for this book".
	import type { Font } from '../api/fonts';
	import { t } from '../i18n/index.svelte';
	import { ownFontId, type FontChoice, type ReaderSettings } from '../reader/settings';

	interface Props {
		settings: ReaderSettings;
		/** The settings of type are this book's own. */
		onlyThisBook: boolean;
		/** The user's fonts; `null` on a server without them. */
		fonts: Font[] | null;
		/** Why the last upload or delete failed. */
		error?: string | null;
		busy?: boolean;
		onupdate: (patch: Partial<ReaderSettings>) => void;
		onbook: (on: boolean) => void;
		onupload: (file: File) => void;
		ondelete: (font: Font) => void;
	}

	let {
		settings,
		onlyThisBook,
		fonts,
		error = null,
		busy = false,
		onupdate,
		onbook,
		onupload,
		ondelete
	}: Props = $props();

	const chosen = $derived(fonts?.find((f) => f.id === ownFontId(settings.font)) ?? null);
</script>

<div class="group">
	<label class="label" for="reader-font">{t('reader.font')}</label>
	<select
		id="reader-font"
		value={settings.font}
		onchange={(e) => onupdate({ font: e.currentTarget.value as FontChoice })}
	>
		<option value="book">{t('common.fontBook')}</option>
		<option value="serif">{t('common.fontSerif')}</option>
		<option value="sans">{t('common.fontSans')}</option>
		<option value="dyslexic">{t('common.fontDyslexic')}</option>
		{#if fonts && fonts.length > 0}
			<optgroup label={t('common.ownFonts')}>
				{#each fonts as font (font.id)}
					<option value={`own:${font.id}`}>{font.name}</option>
				{/each}
			</optgroup>
		{/if}
	</select>
	{#if fonts}
		<div class="own">
			<label class="btn small secondary" title={t('common.fontsHelp')}>
				{t('common.addFont')}
				<input
					class="file"
					type="file"
					accept=".ttf,.otf,.woff2,font/ttf,font/otf,font/woff2"
					disabled={busy}
					onchange={(e) => {
						const file = e.currentTarget.files?.[0];
						e.currentTarget.value = '';
						if (file) onupload(file);
					}}
				/>
			</label>
			{#if chosen}
				<button
					class="btn small secondary"
					type="button"
					disabled={busy}
					onclick={() => chosen && ondelete(chosen)}
				>
					{t('common.removeFont', { name: chosen.name })}
				</button>
			{/if}
		</div>
	{/if}
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
</div>
<label class="check">
	<input
		type="checkbox"
		checked={settings.justified}
		onchange={(e) => onupdate({ justified: e.currentTarget.checked })}
	/>
	{t('common.justified')}
</label>
<label class="check">
	<input type="checkbox" checked={onlyThisBook} onchange={(e) => onbook(e.currentTarget.checked)} />
	{t('common.onlyThisBook')}
</label>

<style>
	.group {
		display: grid;
		gap: 0.35rem;
	}

	.label {
		font-size: 0.85rem;
		color: var(--muted);
	}

	.own {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	/* The label is the button; the input stays reachable with the keyboard. */
	.file {
		position: absolute;
		width: 1px;
		height: 1px;
		opacity: 0;
	}

	label.btn:focus-within {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.check {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}
</style>
