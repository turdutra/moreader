<script lang="ts">
	// The highlights, notes and bookmarks of one book: jump, edit, delete, export. Used by the
	// readers and by the audio player.
	import { HIGHLIGHT_COLORS, type Annotation, type AnnotationPatch } from '../api/reader2';
	import { highlightColor, placeLabel, textOf } from '../annotations/list';
	import { formatTimestamp } from '../format';

	interface Props {
		list: Annotation[];
		loading?: boolean;
		error?: string | null;
		/** The Markdown download (cookie-authorised); null hides the button. */
		exportHref: string | null;
		/** What to say when there is nothing yet. */
		empty: string;
		onjump: (a: Annotation) => void;
		onupdate: (a: Annotation, patch: AnnotationPatch) => void;
		ondelete: (a: Annotation) => void;
	}

	let {
		list,
		loading = false,
		error = null,
		exportHref,
		empty,
		onjump,
		onupdate,
		ondelete
	}: Props = $props();

	/** The annotation with a note whose deletion waits for a second press. */
	let confirming = $state<string | null>(null);

	function remove(a: Annotation) {
		if (a.note && confirming !== a.id) {
			confirming = a.id;
			return;
		}
		confirming = null;
		ondelete(a);
	}

	function saveNote(a: Annotation, value: string) {
		const note = value.trim();
		if (note !== (a.note ?? '')) onupdate(a, { note: note === '' ? null : note });
	}
</script>

<div class="annotations" data-testid="annotations-panel">
	{#if exportHref && list.length > 0}
		<!-- A file download from the server, not a page of the app. -->
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -->
		<a class="btn small secondary export" href={exportHref} download data-sveltekit-reload>
			Export Markdown
		</a>
	{/if}
	{#if error}<p class="alert" role="alert">{error}</p>{/if}
	{#if loading}
		<p class="muted" role="status">Loading…</p>
	{:else if list.length === 0}
		<p class="muted">{empty}</p>
	{:else}
		<ul>
			{#each list as a (a.id)}
				<li>
					<div class="head">
						<button type="button" class="btn small" onclick={() => onjump(a)}>
							{placeLabel(a)}
						</button>
						<button
							type="button"
							class="btn small secondary"
							aria-label="Delete the {a.kind} at {placeLabel(a)}"
							onclick={() => remove(a)}
						>
							{confirming === a.id ? 'Delete with note?' : 'Delete'}
						</button>
					</div>
					{#if a.kind === 'highlight'}
						<blockquote class={highlightColor(a.color)}>{textOf(a).highlight ?? ''}</blockquote>
						<div class="swatches" role="group" aria-label="Colour">
							{#each HIGHLIGHT_COLORS as color (color)}
								<button
									type="button"
									class={['swatch', color]}
									aria-label={color}
									aria-pressed={highlightColor(a.color) === color}
									onclick={() => onupdate(a, { color })}
								></button>
							{/each}
						</div>
					{:else if textOf(a).after}
						<p class="snippet muted">{textOf(a).after}…</p>
					{/if}
					<label>
						<span class="visually-hidden">Note at {placeLabel(a)}</span>
						<textarea
							rows={a.note ? 2 : 1}
							maxlength="4000"
							placeholder="Add a note"
							value={a.note ?? ''}
							onchange={(e) => saveNote(a, e.currentTarget.value)}></textarea>
					</label>
					<div class="date muted">
						{a.kind === 'bookmark' ? 'Bookmark' : 'Highlight'} · {formatTimestamp(a.created_at, '')}
					</div>
				</li>
			{/each}
		</ul>
	{/if}
</div>

<style>
	.annotations {
		display: grid;
		gap: var(--space-3);
		align-content: start;
	}

	.export {
		justify-self: start;
	}

	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: var(--space-4);
	}

	li {
		display: grid;
		gap: var(--space-2);
	}

	.head {
		display: flex;
		justify-content: space-between;
		gap: var(--space-2);
	}

	blockquote {
		margin: 0;
		padding-left: var(--space-2);
		border-left: 4px solid var(--border-strong);
		max-height: 6.5rem;
		overflow: auto;
	}

	.snippet {
		margin: 0;
	}

	textarea {
		width: 100%;
		resize: vertical;
	}

	.date {
		font-size: var(--text-xs);
	}

	.swatches {
		display: flex;
		gap: var(--space-1);
	}

	.swatch {
		width: 1.25rem;
		height: 1.25rem;
		border-radius: var(--radius-pill);
		border: 1px solid var(--border-strong);
		cursor: pointer;
	}

	.swatch[aria-pressed='true'] {
		outline: 2px solid var(--focus);
		outline-offset: 1px;
	}

	.swatch.yellow {
		background: var(--highlight-yellow);
	}
	.swatch.green {
		background: var(--highlight-green);
	}
	.swatch.blue {
		background: var(--highlight-blue);
	}
	.swatch.pink {
		background: var(--highlight-pink);
	}
	.swatch.purple {
		background: var(--highlight-purple);
	}

	blockquote.yellow {
		border-color: var(--highlight-yellow);
	}
	blockquote.green {
		border-color: var(--highlight-green);
	}
	blockquote.blue {
		border-color: var(--highlight-blue);
	}
	blockquote.pink {
		border-color: var(--highlight-pink);
	}
	blockquote.purple {
		border-color: var(--highlight-purple);
	}
</style>
