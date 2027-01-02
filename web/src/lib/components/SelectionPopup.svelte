<script lang="ts">
	// The popup at a selection (colours, note, copy, "Look up" and "Translate"; ADR 0020) and at a
	// highlight that was tapped (colour, note, delete).
	import NoteDialog from './NoteDialog.svelte';
	import { HIGHLIGHT_COLORS, type Annotation } from '../api/reader2';
	import { highlightColor, textOf } from '../annotations/list';
	import { languageName } from '../dictionary/language';
	import { t } from '../i18n/index.svelte';
	import { placePopover } from '../reader/popover';
	import type { ReaderTools } from '../reader/tools.svelte';
	import { savesItself } from '../savesItself';

	interface Props {
		tools: ReaderTools;
		/** Size of the element the selection's coordinates refer to. */
		width: number;
		height: number;
	}

	let { tools, width, height }: Props = $props();

	const POPUP_WIDTH = 384;
	const edited = $derived(tools.edited);
	const box = $derived(tools.editing?.rect ?? tools.selection?.rect ?? null);
	const place = $derived(
		box ? placePopover(box, { width, height }, Math.min(POPUP_WIDTH, width - 16)) : null
	);
	const lookup = $derived(tools.lookup);
	let confirming = $state(false);

	$effect(() => {
		void tools.editing;
		confirming = false;
	});

	// Pressing a button must not drop the selection the button is about.
	function keepSelection(event: MouseEvent) {
		if (!(event.target as HTMLElement).closest('textarea, input, a')) event.preventDefault();
	}

	/** The buttons here take no focus, and Escape closes: what was typed is saved all the same. */
	const noteOf = (a: Annotation) =>
		savesItself(a.note ?? '', (text) => void tools.saveNote(a.id, text));

	/** "Note" on a selection opens the new highlight with the cursor in its note. */
	function focusNote(node: HTMLTextAreaElement) {
		if (tools.editing?.focusNote) node.focus();
	}
</script>

{#snippet swatches(current: string | null, pick: (c: (typeof HIGHLIGHT_COLORS)[number]) => void)}
	<div class="swatches" role="group" aria-label={t('common.highlight')}>
		{#each HIGHLIGHT_COLORS as color (color)}
			<button
				type="button"
				class={['swatch', color]}
				aria-label={t('reader.highlightColor', { color: t(`common.color.${color}`) })}
				title={t('reader.highlightColor', { color: t(`common.color.${color}`) })}
				aria-pressed={current === color}
				onclick={() => pick(color)}
			></button>
		{/each}
	</div>
{/snippet}

{#if tools.clip}
	<NoteDialog
		title={t('web.clippings.saveAs')}
		busy={tools.clipBusy}
		error={tools.clipError}
		onsave={(note) => void tools.saveClip(note)}
		onclose={() => (tools.clip = null)}
	>
		<blockquote class="clip-words">{tools.clip.text}</blockquote>
	</NoteDialog>
{/if}

{#if place && (tools.selection || edited)}
	<div
		class={['popup', { above: place.bottom !== undefined && !edited }]}
		role="dialog"
		tabindex="-1"
		aria-label={edited ? t('common.highlight') : t('reader.selection')}
		data-testid="selection-popup"
		style:left="{place.left}px"
		style:top={place.top === undefined ? 'auto' : `${place.top}px`}
		style:bottom={place.bottom === undefined ? 'auto' : `${place.bottom}px`}
		style:max-height="{place.maxHeight}px"
		onmousedown={keepSelection}
	>
		{#if edited}
			<div class="tools">
				{@render swatches(highlightColor(edited.color), (c) => void tools.recolor(c))}
				<button type="button" class="btn small secondary" onclick={() => void tools.copy()}>
					{t('reader.copy')}
				</button>
				<button type="button" class="btn small secondary" onclick={() => tools.saveAsClipping()}>
					{t('web.clippings.saveAs')}
				</button>
				<button type="button" class="btn small secondary" onclick={() => tools.close()}>
					{t('common.close')}
				</button>
			</div>
			<p class="quote">{textOf(edited).highlight ?? ''}</p>
			<label class="note">
				<span>{t('common.note')}</span>
				{#key edited.id}
					<textarea
						rows="3"
						maxlength="4000"
						value={tools.typedNote(edited)}
						{@attach focusNote}
						{@attach noteOf(edited)}></textarea>
				{/key}
			</label>
			<button
				type="button"
				class="btn small danger"
				onclick={() => {
					if (edited.note && !confirming) confirming = true;
					else void tools.removeEdited();
				}}
			>
				{confirming ? t('web.reader.deleteBoth') : t('web.reader.deleteHighlight')}
			</button>
		{:else if tools.selection}
			<div class="tools">
				<button type="button" class="btn small" onclick={() => tools.saveAsClipping()}>
					{t('web.clippings.saveAs')}
				</button>
				{#if tools.enabled}
					{@render swatches(null, (c) => void tools.highlight(c))}
					<button
						type="button"
						class="btn small secondary"
						onclick={() => void tools.highlight('yellow', true)}
					>
						{t('common.note')}
					</button>
				{/if}
				<button type="button" class="btn small secondary" onclick={() => void tools.copy()}>
					{t('reader.copy')}
				</button>
				{#if tools.canLookUp}
					<button
						type="button"
						class="btn small secondary"
						aria-expanded={tools.panel === 'lookup'}
						onclick={() => tools.toggle('lookup')}
					>
						{t('reader.lookUp')}
					</button>
				{/if}
				{#if tools.canTranslate}
					<button
						type="button"
						class="btn small secondary"
						aria-expanded={tools.panel === 'translate'}
						onclick={() => tools.toggle('translate')}
					>
						{t('reader.translate')}
					</button>
				{/if}
			</div>

			<!-- Always there, so that a screen reader hears what comes into it. -->
			<div class="lookup" aria-live="polite">
				{#if tools.panel === 'translate' && lookup.translation !== 'hidden'}
					<section aria-label={t('reader.translation')}>
						<h2>{t('reader.translationOf', { language: languageName(lookup.target) })}</h2>
						{#if lookup.translation === 'loading'}
							<p class="muted">{t('reader.translating')}</p>
						{:else if lookup.translation === 'too-long'}
							<p class="muted">{t('reader.tooLongTranslate')}</p>
						{:else if lookup.translation === 'error'}
							<p class="muted">
								{t('reader.couldNotTranslate', { why: lookup.translationProblem ?? '' })}
							</p>
						{:else}
							<p class="translated" lang={lookup.target}>{lookup.translated}</p>
						{/if}
					</section>
				{/if}
				{#if tools.panel === 'lookup' && lookup.dictionary !== 'hidden'}
					<section aria-label={t('reader.dictionary')}>
						<h2>{t('reader.dictionaryOf', { language: languageName(lookup.source) })}</h2>
						{#if lookup.dictionary === 'loading'}
							<p class="muted">{t('reader.lookingUp')}</p>
						{:else if lookup.dictionary === 'error'}
							<p class="muted">
								{t('reader.couldNotLookUp', { why: lookup.dictionaryProblem ?? '' })}
							</p>
						{:else if lookup.dictionary === 'no-dictionary'}
							<p class="muted">
								{t('reader.noDictionary', { language: languageName(lookup.source) })}
							</p>
						{:else if lookup.entries.length === 0}
							<p class="muted">{t('reader.noEntry', { word: lookup.text })}</p>
						{:else}
							{#each lookup.entries as entry, i (i)}
								<article>
									<h3>
										<span lang={lookup.source}>{entry.word}</span>
										{#if entry.pos}<span class="pos">{entry.pos}</span>{/if}
									</h3>
									<ol>
										{#each entry.senses.slice(0, 5) as sense, j (j)}
											<li>
												{sense.gloss}
												{#each sense.examples.slice(0, 2) as example, k (k)}
													<div class="example" lang={lookup.source}>{example}</div>
												{/each}
											</li>
										{/each}
									</ol>
									{#if entry.translations.length > 0}
										<p class="translations">
											{languageName(lookup.target)}:
											<span lang={lookup.target}>{entry.translations.join(', ')}</span>
										</p>
									{/if}
								</article>
							{/each}
							<p class="attribution">
								{t('reader.from')}
								<a href="https://en.wiktionary.org/" target="_blank" rel="noopener noreferrer">
									Wiktionary
								</a>, CC BY-SA.
							</p>
						{/if}
					</section>
				{/if}
			</div>
		{/if}
		{#if tools.message}<p class="message" role="status">{tools.message}</p>{/if}
	</div>
{/if}

<style>
	.clip-words {
		margin: 0;
		max-height: 30vh;
		overflow: auto;
		padding-left: 0.75rem;
		border-left: 4px solid var(--accent);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}

	.popup {
		position: absolute;
		z-index: 4;
		width: min(24rem, calc(100% - 1rem));
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		padding: var(--space-3);
		overflow-y: auto;
		background: var(--surface-raised);
		color: var(--text);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		box-shadow: var(--shadow-lg);
		font-size: var(--text-sm);
	}

	.popup > * {
		flex: 0 0 auto;
	}

	/* Over the selection it grows upwards: the buttons stay at its foot, where they were pressed,
	   and the answer opens above them. */
	.popup.above {
		overflow: hidden;
	}

	.popup.above .lookup {
		order: -1;
		flex: 0 1 auto;
		min-height: 0;
		overflow-y: auto;
	}

	.tools {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		align-items: center;
	}

	.swatches {
		display: flex;
		gap: var(--space-1);
	}

	.swatch {
		width: 1.6rem;
		height: 1.6rem;
		border-radius: var(--radius-pill);
		border: 1px solid var(--border-strong);
		cursor: pointer;
	}

	.swatch[aria-pressed='true'] {
		outline: 2px solid var(--focus);
		outline-offset: 1px;
	}

	.yellow {
		background: var(--highlight-yellow);
	}
	.green {
		background: var(--highlight-green);
	}
	.blue {
		background: var(--highlight-blue);
	}
	.pink {
		background: var(--highlight-pink);
	}
	.purple {
		background: var(--highlight-purple);
	}

	.quote {
		margin: 0;
		color: var(--muted);
		max-height: 4.5rem;
		overflow: hidden;
	}

	.note {
		display: grid;
		gap: var(--space-1);
		color: var(--muted);
	}

	.note textarea {
		width: 100%;
		resize: vertical;
	}

	h2 {
		margin: 0;
		font-family: var(--font-ui);
		font-size: var(--text-xs);
		color: var(--muted);
	}

	h3 {
		margin: var(--space-2) 0 0;
		font-size: var(--text-base);
	}

	.pos {
		margin-left: var(--space-1);
		font-size: var(--text-xs);
		font-weight: var(--weight-regular);
		color: var(--muted);
	}

	ol {
		margin: var(--space-1) 0 0;
		padding-left: 1.2rem;
	}

	section p {
		margin: var(--space-1) 0 0;
	}

	.translated {
		font-size: var(--text-base);
	}

	.example {
		color: var(--muted);
	}

	.translations,
	.message {
		margin: 0;
	}

	.attribution {
		color: var(--muted);
		font-size: var(--text-xs);
	}

	/* On a phone the popup is a sheet at the bottom, clear of the system's selection menu. */
	@media (max-width: 36rem) {
		.popup {
			left: 0 !important;
			right: 0;
			top: auto !important;
			bottom: 0 !important;
			width: 100%;
			max-height: 50% !important;
			border-radius: var(--radius-lg) var(--radius-lg) 0 0;
		}
	}
</style>
