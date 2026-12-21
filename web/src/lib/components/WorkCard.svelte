<script lang="ts">
	// One book in a grid: cover, title, credits. With ADR 0014 it can be selected (several at once
	// go to a folder together), shows that I hid it, and has a menu (hide, add to a folder).
	import { resolve } from '$app/paths';
	import type { OrganisedWork } from '../api/organise';
	import type { ComicWorkSummary } from '../api/comics';
	import { groupCredits, joinNames } from '../format';
	import { t } from '../i18n/index.svelte';
	import { hideLabel } from '../organise/hidden';
	import { seriesCardLabel } from '../series';
	import Cover from './Cover.svelte';
	import KindBadge from './KindBadge.svelte';
	import Stars from './Stars.svelte';

	interface Props {
		work: OrganisedWork;
		/** Show a checkbox (the grid is in "select" mode). */
		selectable?: boolean;
		selected?: boolean;
		onselect?: (work: OrganisedWork, selected: boolean) => void;
		/** Show the "…" menu. Off when the server has no folders or hiding. */
		menu?: boolean;
		onhide?: (work: OrganisedWork) => void;
		onunhide?: (work: OrganisedWork) => void;
		onadd?: (work: OrganisedWork) => void;
		/** In a folder: take the work out of it. */
		onremove?: (work: OrganisedWork) => void;
	}

	let {
		work,
		selectable = false,
		selected = false,
		onselect,
		menu = false,
		onhide,
		onunhide,
		onadd,
		onremove
	}: Props = $props();

	const credit = $derived.by(() => {
		const groups = groupCredits(work.authors);
		return joinNames(groups.authors.length > 0 ? groups.authors : work.authors);
	});
	const seriesLabel = $derived(seriesCardLabel(work as ComicWorkSummary));
	const hidden = $derived(work.hidden === true);

	let open = $state(false);
	let root: HTMLElement | undefined = $state();
	let trigger: HTMLButtonElement | undefined = $state();
	let list: HTMLElement | undefined = $state();

	function close(refocus = false) {
		open = false;
		if (refocus) trigger?.focus();
	}

	function onWindowClick(event: MouseEvent) {
		if (open && root && !root.contains(event.target as Node)) close();
	}

	function onMenuKey(event: KeyboardEvent) {
		if (event.key === 'Escape') {
			event.preventDefault();
			close(true);
			return;
		}
		if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
		const items = Array.from(list?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
		const at = items.indexOf(document.activeElement as HTMLElement);
		const next = event.key === 'ArrowDown' ? at + 1 : at - 1;
		event.preventDefault();
		items[(next + items.length) % items.length]?.focus();
	}

	function toggleMenu() {
		open = !open;
		if (open) queueMicrotask(() => list?.querySelector<HTMLElement>('[role="menuitem"]')?.focus());
	}

	function choose(action: ((work: OrganisedWork) => void) | undefined) {
		close();
		action?.(work);
	}
</script>

<svelte:window onclick={onWindowClick} />

<div class={['card-item', { dim: hidden }]} bind:this={root} data-testid="work-card">
	<a class="book" href={resolve('/works/[id]', { id: String(work.id) })}>
		<span class="coverwrap">
			<Cover
				workId={work.id}
				title={work.title}
				by={credit}
				hasCover={work.cover_url !== null && work.cover_url !== undefined}
			/>
			{#if work.needs_review}
				<span class="review-badge" data-testid="needs-review">{t('common.needsReview')}</span>
			{/if}
			{#if work.my_read_status === 'finished'}
				<span class="finished" data-testid="finished" title={t('common.finished')}>
					<svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
						<path d="M3.5 8.5l3 3 6-7" />
					</svg>
					<span class="visually-hidden">{t('common.finished')}</span>
				</span>
			{/if}
		</span>
		<span class="title">{work.title}</span>
		{#if credit}<span class="by muted">{credit}</span>{/if}
		{#if seriesLabel}
			<span class="by muted" data-testid="series-label">{seriesLabel}</span>
		{/if}
		{#if work.my_rating_half_stars}
			<Stars halfStars={work.my_rating_half_stars} size="0.9rem" />
		{/if}
		<KindBadge kinds={work.kinds} missing={work.missing} />
	</a>

	<div class="overlay">
		{#if hidden}<span class="hidden-badge" data-testid="hidden-badge">
				{t('web.work.hiddenBadge')}
			</span>{/if}

		{#if selectable}
			<label class="pick">
				<input
					type="checkbox"
					checked={selected}
					onchange={(e) => onselect?.(work, e.currentTarget.checked)}
				/>
				<span class="visually-hidden">{t('web.work.select', { title: work.title })}</span>
			</label>
		{/if}

		{#if menu}
			<div class="menu">
				<button
					bind:this={trigger}
					class="dots"
					type="button"
					aria-haspopup="menu"
					aria-expanded={open}
					aria-label={t('web.work.actionsFor', { title: work.title })}
					onclick={toggleMenu}
				>
					<svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
						<circle cx="3" cy="8" r="1.4" />
						<circle cx="8" cy="8" r="1.4" />
						<circle cx="13" cy="8" r="1.4" />
					</svg>
				</button>
				{#if open}
					<ul
						role="menu"
						bind:this={list}
						aria-label={t('web.work.actionsFor', { title: work.title })}
						onkeydown={onMenuKey}
					>
						<li role="none">
							<button role="menuitem" type="button" onclick={() => choose(onadd)}>
								{t('common.addToFolder')}
							</button>
						</li>
						{#if onremove}
							<li role="none">
								<button role="menuitem" type="button" onclick={() => choose(onremove)}>
									{t('web.work.removeFromFolder')}
								</button>
							</li>
						{/if}
						<li role="none">
							<button
								role="menuitem"
								type="button"
								onclick={() => choose(hidden ? onunhide : onhide)}
							>
								{hideLabel(hidden)}
							</button>
						</li>
					</ul>
				{/if}
			</div>
		{/if}
	</div>
</div>

<style>
	.review-badge {
		position: absolute;
		bottom: var(--space-1);
		left: var(--space-1);
		z-index: 1;
		padding: 0 0.5rem;
		border: 1px solid var(--warning);
		border-radius: var(--radius-pill);
		background: var(--surface-raised);
		color: var(--warning);
		font-size: var(--text-xs);
		font-weight: var(--weight-bold);
	}

	.card-item {
		position: relative;
	}

	.card-item.dim .book {
		opacity: 0.5;
	}

	.book {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 0.25rem;
		color: inherit;
		text-decoration: none;
		border-radius: 8px;
	}

	.coverwrap {
		position: relative;
		display: block;
		width: 100%;
	}

	.finished {
		position: absolute;
		top: 0.35rem;
		right: 0.35rem;
		width: 1.4rem;
		height: 1.4rem;
		display: grid;
		place-items: center;
		border-radius: 50%;
		background: var(--ok);
		color: var(--bg);
		box-shadow: var(--shadow-sm);
	}

	.finished svg {
		width: 1rem;
		height: 1rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 2.2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.book:hover .title {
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
		font-size: 0.85rem;
		line-height: 1.25;
		display: -webkit-box;
		-webkit-line-clamp: 1;
		line-clamp: 1;
		-webkit-box-orient: vertical;
		overflow: hidden;
		overflow-wrap: anywhere;
	}

	.hidden-badge {
		position: absolute;
		bottom: 0.35rem;
		left: 0.35rem;
		padding: 0 0.5rem;
		border-radius: var(--radius-pill);
		background: var(--surface-raised);
		border: 1px solid var(--border-strong);
		color: var(--text);
		font-size: 0.72rem;
		font-weight: 700;
		text-transform: uppercase;
		pointer-events: none;
	}

	.pick {
		position: absolute;
		top: 0.3rem;
		left: 0.3rem;
		display: grid;
		place-items: center;
		width: 1.9rem;
		height: 1.9rem;
		border-radius: var(--radius-sm);
		background: var(--surface-raised);
		border: 1px solid var(--border-strong);
		cursor: pointer;
	}

	.pick input {
		width: 1.1rem;
		height: 1.1rem;
		margin: 0;
	}

	/* Sits over the cover (same 2:3 box) without blocking the link under it. */
	.overlay {
		position: absolute;
		top: 0;
		left: 0;
		right: 0;
		aspect-ratio: 2 / 3;
		pointer-events: none;
	}

	.overlay > * {
		pointer-events: auto;
	}

	.menu {
		position: absolute;
		bottom: 0.3rem;
		right: 0.3rem;
	}

	.dots {
		display: grid;
		place-items: center;
		width: 1.9rem;
		height: 1.9rem;
		padding: 0;
		border: 1px solid var(--border-strong);
		border-radius: var(--radius-sm);
		background: var(--surface-raised);
		color: var(--text);
		cursor: pointer;
	}

	.dots:hover {
		background: var(--accent-soft);
	}

	.dots svg {
		width: 1.1rem;
		height: 1.1rem;
		fill: currentColor;
	}

	ul {
		position: absolute;
		right: 0;
		bottom: calc(100% + 0.25rem);
		z-index: 5;
		min-width: 12rem;
		margin: 0;
		padding: 0.25rem;
		list-style: none;
		background: var(--surface-raised);
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		box-shadow: var(--shadow-lg);
	}

	ul button {
		display: block;
		width: 100%;
		padding: 0.45rem 0.7rem;
		border: 0;
		border-radius: var(--radius-sm);
		background: transparent;
		color: var(--text);
		text-align: left;
		cursor: pointer;
	}

	ul button:hover,
	ul button:focus-visible {
		background: var(--accent-soft);
	}
</style>
