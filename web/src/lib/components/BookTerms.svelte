<script lang="ts">
	// The genres and tags of a book on its page (ADR 0036): the first few, the rest after "+5". A
	// tap filters the Library; the pencil, for who may identify books, corrects them.
	import { resolve } from '$app/paths';
	import { t } from '../i18n/index.svelte';
	import { genreName } from '../library/genres';
	import { remember } from '../library/remember';
	import { FIRST_TERMS, termsOf } from '../library/terms';
	import PencilIcon from './PencilIcon.svelte';

	interface Props {
		genres: string[];
		tags: string[];
		/** Shows the pencil. */
		onedit?: () => void;
	}

	let { genres, tags, onedit }: Props = $props();

	let all = $state(false);
	const terms = $derived(termsOf(genres, tags));
	const shown = $derived(all ? terms : terms.slice(0, FIRST_TERMS));
	const rest = $derived(terms.length - FIRST_TERMS);
</script>

{#if terms.length > 0 || onedit}
	<section aria-labelledby="terms-h">
		<div class="head">
			<h2 id="terms-h">{t('common.genresAndTags')}</h2>
			{#if onedit}
				<button
					class="edit"
					type="button"
					aria-haspopup="dialog"
					aria-label={t('common.editGenresAndTags')}
					title={t('common.editGenresAndTags')}
					onclick={onedit}
				>
					<PencilIcon />
				</button>
			{/if}
		</div>
		<ul id="terms-list">
			{#each shown as term (`${term.kind}:${term.value}`)}
				<li>
					<a
						class="chip"
						href="{resolve('/')}?{term.kind}={encodeURIComponent(term.value)}"
						onclick={() => term.kind === 'genre' && remember('genre', [term.value])}
					>
						{term.kind === 'genre' ? genreName(term.value) : term.value}
					</a>
				</li>
			{/each}
			{#if rest > 0}
				<li>
					<button
						class="more"
						type="button"
						aria-expanded={all}
						aria-controls="terms-list"
						aria-label={all ? undefined : t('common.moreCount', { count: rest })}
						onclick={() => (all = !all)}
					>
						{all ? t('common.less') : `+${rest}`}
						<span aria-hidden="true">{all ? '▴' : '▾'}</span>
					</button>
				</li>
			{/if}
		</ul>
	</section>
{/if}

<style>
	section {
		margin-bottom: var(--space-4);
		padding-top: var(--space-3);
		border-top: 1px solid var(--border);
	}

	.head {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		justify-content: space-between;
		margin-bottom: 0.4rem;
	}

	h2 {
		margin: 0;
		font-family: var(--font-ui);
		font-size: var(--text-base);
		font-weight: var(--weight-bold);
	}

	ul {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.chip {
		display: inline-block;
		padding: 0.3rem 0.8rem;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-pill);
		color: var(--text);
		font-size: var(--text-sm);
		text-decoration: none;
		overflow-wrap: anywhere;
	}

	.chip:hover {
		background: var(--accent-soft);
		color: var(--text);
	}

	.edit,
	.more {
		padding: 0.2rem 0.4rem;
		border: 0;
		border-radius: var(--radius-sm);
		background: none;
		cursor: pointer;
	}

	.edit {
		color: var(--muted);
	}

	.edit:hover,
	.more:hover {
		background: var(--accent-soft);
	}

	.more {
		color: var(--accent);
		font-size: var(--text-sm);
		font-weight: var(--weight-bold);
	}
</style>
