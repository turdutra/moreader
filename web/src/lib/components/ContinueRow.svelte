<script lang="ts">
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import { listContinue, type ContinueEntry, type ContinueOther } from '../api/progress';
	import { cardLine, isAudio, readQuery, type Opens } from '../continueRow';
	import { joinNames } from '../format';
	import { t } from '../i18n/index.svelte';
	import { openAudio, player } from '../player/player.svelte';
	import BookIcon from './BookIcon.svelte';
	import Cover from './Cover.svelte';
	import HeadphonesIcon from './HeadphonesIcon.svelte';

	let entries = $state<ContinueEntry[]>([]);

	onMount(() => {
		let current = true;
		// The row is a convenience: a failure just leaves it out.
		listContinue(12)
			.then((list) => {
				if (current) entries = list;
			})
			.catch(() => undefined);
		return () => {
			current = false;
		};
	});

	const href = (itemId: number) => resolve('/read/[itemId]', { itemId: String(itemId) });
	const playing = (what: Opens) => player.itemId === what.item_id && player.playing;
	/** The volume after the one that was finished is listened to from its beginning. */
	const listen = (itemId: number, next = false) =>
		openAudio(itemId, next ? { autoplay: true, from: 0 } : { autoplay: true });
</script>

<!-- The book's other format, used lately too: one click as well. -->
{#snippet otherFormat(other: ContinueOther, title: string)}
	{#if isAudio(other)}
		<button
			class="other"
			type="button"
			aria-label={t('web.continue.listenTo', { title })}
			title={t('common.listen')}
			aria-pressed={playing(other)}
			onclick={() => listen(other.item_id)}
		>
			<HeadphonesIcon />
		</button>
	{:else}
		<a
			class="other"
			href={href(other.item_id)}
			aria-label={t('web.continue.read', { title })}
			title={t('common.read')}
		>
			<BookIcon />
		</a>
	{/if}
{/snippet}

{#if entries.length > 0}
	<section class="continue" aria-labelledby="continue-heading" data-testid="continue-row">
		<h2 id="continue-heading">{t('common.continue')}</h2>
		<ul>
			{#each entries as entry (entry.item_id)}
				<li>
					{#snippet body()}
						<Cover
							workId={entry.work_id}
							title={entry.title}
							by={joinNames(entry.authors)}
							hasCover={entry.cover_url !== null && entry.cover_url !== undefined}
						/>
						<span class="title">{entry.title}</span>
						<span class="muted by">
							{#if entry.next}<strong>{cardLine(entry)}</strong>{:else}{cardLine(entry)}{/if}
						</span>
						<span
							class={['meter', { unused: entry.next }]}
							role="progressbar"
							aria-label={t('web.continue.progress')}
							aria-valuemin="0"
							aria-valuemax="100"
							aria-valuenow={Math.round(entry.percent)}
						>
							<span style:width="{Math.min(100, Math.max(0, entry.percent))}%"></span>
						</span>
					{/snippet}
					{#if isAudio(entry)}
						<button
							class="card-link"
							aria-label={t('web.continue.listenTo', { title: entry.title })}
							aria-pressed={playing(entry)}
							onclick={() => listen(entry.item_id, entry.next)}
						>
							{@render body()}
						</button>
					{:else}
						<!-- eslint-disable svelte/no-navigation-without-resolve -- resolved, with a query -->
						<a
							class="card-link"
							href={href(entry.item_id) + readQuery(entry)}
							aria-label={t('web.continue.read', { title: entry.title })}
						>
							{@render body()}
						</a>
						<!-- eslint-enable svelte/no-navigation-without-resolve -->
					{/if}
					{#if entry.other}{@render otherFormat(entry.other, entry.title)}{/if}
				</li>
			{/each}
		</ul>
	</section>
{/if}

<style>
	.continue {
		margin-bottom: 1.75rem;
	}

	ul {
		display: flex;
		gap: 1rem;
		list-style: none;
		margin: 0;
		padding: 0 0 0.5rem;
		overflow-x: auto;
		scroll-snap-type: x proximity;
	}

	li {
		--card: 8.5rem;
		position: relative;
		flex: 0 0 var(--card);
		scroll-snap-align: start;
	}

	/* On the cover (2:3), in its lower corner. */
	.other {
		position: absolute;
		top: calc(var(--card) * 1.5 - 3.4rem);
		right: 0.4rem;
		display: grid;
		place-items: center;
		width: 3rem;
		height: 3rem;
		padding: 0;
		border: 1px solid var(--border);
		border-radius: 50%;
		background: var(--surface);
		color: var(--accent);
		font-size: 1.15rem;

		cursor: pointer;
	}

	.other:hover {
		background: var(--accent);
		color: var(--accent-text);
	}

	.by strong {
		color: var(--accent);
	}

	.card-link {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 0.25rem;
		width: 100%;
		padding: 0;
		border: 0;
		background: transparent;
		color: inherit;
		font: inherit;
		text-align: left;
		text-decoration: none;
		cursor: pointer;
		border-radius: 8px;
	}

	.card-link:hover .title {
		color: var(--accent);
	}

	.title {
		font-weight: 600;
		line-height: 1.25;
		margin-top: 0.35rem;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
		overflow-wrap: anywhere;
	}

	.by {
		font-size: 0.82rem;
		line-height: 1.25;
	}

	.meter {
		display: block;
		width: 100%;
		height: 4px;
		border-radius: 2px;
		background: var(--border);
		overflow: hidden;
	}

	/* Keeps the cards of one height. */
	.meter.unused {
		visibility: hidden;
	}

	.meter span {
		display: block;
		height: 100%;
		background: var(--accent);
	}
</style>
