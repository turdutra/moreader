<script lang="ts">
	import { onDestroy, onMount } from 'svelte';
	import type { ProgressInfo } from '../api/progress';
	import { errorMessage } from '../format';
	import {
		createEpubEngine,
		type BookInfo,
		type EpubEngine,
		type FileHint,
		type Relocation,
		type TocItem
	} from '../reader/epub';
	import { epubLocator, parseLocator, percentOf, restoreTarget } from '../reader/locator';
	import { actionForKey, type PageAction } from '../reader/pageActions';
	import { createProgressSaver, nowSeconds, type ProgressSaver } from '../reader/progressSaver';
	import {
		FONT_PERCENT_MAX,
		FONT_PERCENT_MIN,
		FONT_PERCENT_STEP,
		LINE_HEIGHT_MAX,
		LINE_HEIGHT_MIN,
		LINE_HEIGHT_STEP,
		loadSettings,
		normalizeSettings,
		saveSettings,
		themeColors,
		type ReaderSettings
	} from '../reader/settings';

	interface Props {
		itemId: number;
		/** Where the EPUB bytes come from (`/api/v1/files/{id}/content`). */
		fileUrl: string;
		title: string;
		/** Link back to the book's page. */
		backHref: string;
		initial: ProgressInfo | null;
		/** Name and MIME type for foliate-js: MOBI, AZW3 and FB2 open here too (ADR 0012). */
		fileHint?: FileHint;
	}

	let { itemId, fileUrl, title, backHref, initial, fileHint }: Props = $props();

	let host: HTMLElement | undefined = $state();
	let engine: EpubEngine | null = null;
	let saver: ProgressSaver | null = null;

	let phase = $state<'loading' | 'ready' | 'error'>('loading');
	let failure = $state<string | null>(null);
	let book = $state<BookInfo | null>(null);
	let fraction = $state(0);
	let dragFraction = $state<number | null>(null);
	let where = $state('');
	let tocHref = $state<string | null>(null);
	let chrome = $state(true);
	let panel = $state<'none' | 'toc' | 'settings'>('none');
	let systemDark = $state(false);
	let settings = $state<ReaderSettings>(
		loadSettings(typeof localStorage === 'undefined' ? null : localStorage)
	);
	let conflict = $state<ProgressInfo | null>(null);
	// Positions are not saved until the saved one has been restored (opening must not overwrite it).
	let tracking = false;

	const colors = $derived(themeColors(settings.theme, systemDark));
	const shownFraction = $derived(dragFraction ?? fraction);
	const percentText = $derived(`${Math.round(shownFraction * 100)}%`);

	function update(patch: Partial<ReaderSettings>) {
		settings = normalizeSettings({ ...settings, ...patch });
	}

	$effect(() => {
		const snapshot = $state.snapshot(settings);
		const dark = systemDark;
		saveSettings(typeof localStorage === 'undefined' ? null : localStorage, snapshot);
		if (phase === 'ready') engine?.apply(snapshot, dark);
	});

	function onRelocate(r: Relocation) {
		fraction = r.fraction;
		tocHref = r.tocHref;
		where = r.tocLabel ?? '';
		if (!tracking) return;
		saver?.save({
			locator: epubLocator({
				href: r.href,
				title: r.tocLabel,
				progression: r.progression,
				totalProgression: r.fraction,
				cfi: r.cfi
			}),
			percent: percentOf(r.fraction),
			updated_at: nowSeconds()
		});
	}

	async function act(action: PageAction) {
		if (action === 'toggle-chrome') {
			chrome = !chrome;
			if (!chrome) panel = 'none';
			return;
		}
		tracking = true;
		if (action === 'next') await engine?.next();
		else await engine?.prev();
	}

	function onKeydown(event: KeyboardEvent) {
		const target = event.target as HTMLElement | null;
		if (target && ['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName)) return;
		if (event.key === 'Escape') {
			panel = 'none';
			return;
		}
		const action = actionForKey(event.key, book?.rtl ?? false);
		if (action) {
			event.preventDefault();
			void act(action);
		}
	}

	async function goToToc(item: TocItem) {
		tracking = true;
		panel = 'none';
		await engine?.goToHref(item.href);
	}

	async function jumpToConflict() {
		const current = conflict;
		conflict = null;
		if (!current) return;
		tracking = false;
		await engine?.restore(restoreTarget(parseLocator(current.locator)));
		setTimeout(() => (tracking = true), 400);
	}

	onMount(() => {
		const query = window.matchMedia('(prefers-color-scheme: dark)');
		systemDark = query.matches;
		const onScheme = (e: MediaQueryListEvent) => (systemDark = e.matches);
		query.addEventListener('change', onScheme);

		saver = createProgressSaver(itemId, { onStale: (current) => (conflict = current) });
		const instance = createEpubEngine();
		engine = instance;
		instance.onRelocate(onRelocate);
		instance.onAction((a) => void act(a));

		void (async () => {
			try {
				if (!host) return;
				book = await instance.open(fileUrl, host, fileHint);
				instance.apply($state.snapshot(settings), systemDark);
				phase = 'ready';
				const target = initial ? restoreTarget(parseLocator(initial.locator)) : null;
				await instance.restore(target);
				// Late relocations from the restore itself must not count as reading.
				setTimeout(() => (tracking = true), 400);
			} catch (e) {
				failure = errorMessage(e);
				phase = 'error';
			}
		})();

		return () => query.removeEventListener('change', onScheme);
	});

	onDestroy(() => {
		saver?.dispose();
		engine?.destroy();
	});
</script>

<svelte:window onkeydown={onKeydown} />

<div
	class="reader"
	style:--reader-bg={colors.background}
	style:--reader-fg={colors.text}
	style:--reader-link={colors.link}
	data-testid="epub-reader"
>
	<header class="bar top" hidden={!chrome}>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
		<a class="back" href={backHref} aria-label="Back to the book">←</a>
		<h1 class="title">{book?.title || title}</h1>
		<button
			class="btn"
			aria-expanded={panel === 'toc'}
			onclick={() => (panel = panel === 'toc' ? 'none' : 'toc')}
		>
			Contents
		</button>
		<button
			class="btn"
			aria-expanded={panel === 'settings'}
			onclick={() => (panel = panel === 'settings' ? 'none' : 'settings')}
		>
			Aa
		</button>
	</header>

	<div class="stage">
		<div class="host" bind:this={host}></div>

		{#if phase === 'loading'}
			<p class="center" role="status">Opening the book…</p>
		{:else if phase === 'error'}
			<div class="center" role="alert">
				<p>{failure}</p>
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved by the page -->
				<a class="btn" href={backHref}>Back to the book</a>
			</div>
		{/if}

		{#if conflict}
			<div class="banner" role="status">
				Another device is further along ({Math.round(conflict.percent)}%).
				<button class="btn small" onclick={jumpToConflict}>Jump there</button>
				<button class="btn small secondary" onclick={() => (conflict = null)}>Stay here</button>
			</div>
		{/if}

		{#if panel === 'toc'}
			<aside class="panel" aria-label="Table of contents">
				{#snippet entries(items: TocItem[], depth: number)}
					<ul style:--depth={depth}>
						{#each items as item, i (i)}
							<li>
								<button class={{ current: item.href === tocHref }} onclick={() => goToToc(item)}>
									{item.label}
								</button>
								{#if item.subitems}{@render entries(item.subitems, depth + 1)}{/if}
							</li>
						{/each}
					</ul>
				{/snippet}
				{#if book && book.toc.length > 0}
					{@render entries(book.toc, 0)}
				{:else}
					<p class="muted">This book has no table of contents.</p>
				{/if}
			</aside>
		{:else if panel === 'settings'}
			<aside class="panel settings" aria-label="Reading settings">
				<div class="group">
					<span class="label">Layout</span>
					<div class="seg">
						<button
							aria-pressed={settings.flow === 'paginated'}
							onclick={() => update({ flow: 'paginated' })}
						>
							Pages
						</button>
						<button
							aria-pressed={settings.flow === 'scrolled'}
							onclick={() => update({ flow: 'scrolled' })}
						>
							Scroll
						</button>
					</div>
				</div>
				<div class="group">
					<span class="label">Text size {settings.fontPercent}%</span>
					<div class="seg">
						<button
							aria-label="Smaller text"
							disabled={settings.fontPercent <= FONT_PERCENT_MIN}
							onclick={() => update({ fontPercent: settings.fontPercent - FONT_PERCENT_STEP })}
						>
							A−
						</button>
						<button
							aria-label="Larger text"
							disabled={settings.fontPercent >= FONT_PERCENT_MAX}
							onclick={() => update({ fontPercent: settings.fontPercent + FONT_PERCENT_STEP })}
						>
							A+
						</button>
					</div>
				</div>
				<div class="group">
					<span class="label">Line spacing {settings.lineHeight}</span>
					<div class="seg">
						<button
							aria-label="Tighter lines"
							disabled={settings.lineHeight <= LINE_HEIGHT_MIN}
							onclick={() => update({ lineHeight: settings.lineHeight - LINE_HEIGHT_STEP })}
						>
							−
						</button>
						<button
							aria-label="Looser lines"
							disabled={settings.lineHeight >= LINE_HEIGHT_MAX}
							onclick={() => update({ lineHeight: settings.lineHeight + LINE_HEIGHT_STEP })}
						>
							+
						</button>
					</div>
				</div>
				<div class="group">
					<span class="label">Margins</span>
					<div class="seg">
						{#each ['narrow', 'normal', 'wide'] as const as m (m)}
							<button aria-pressed={settings.margin === m} onclick={() => update({ margin: m })}>
								{m}
							</button>
						{/each}
					</div>
				</div>
				<div class="group">
					<span class="label">Theme</span>
					<div class="seg">
						{#each ['auto', 'light', 'sepia', 'dark'] as const as t (t)}
							<button aria-pressed={settings.theme === t} onclick={() => update({ theme: t })}>
								{t}
							</button>
						{/each}
					</div>
				</div>
				{#if book?.fixedLayout}
					<p class="muted">This book has a fixed layout: size and margins do not apply.</p>
				{/if}
			</aside>
		{/if}
	</div>

	<footer class="bar bottom" hidden={!chrome}>
		<span class="where" title={where}>{where}</span>
		<input
			type="range"
			aria-label="Position in the book"
			min="0"
			max="1000"
			step="1"
			value={Math.round(shownFraction * 1000)}
			disabled={phase !== 'ready'}
			dir={book?.rtl ? 'rtl' : 'ltr'}
			oninput={(e) => (dragFraction = Number((e.currentTarget as HTMLInputElement).value) / 1000)}
			onchange={async (e) => {
				const value = Number((e.currentTarget as HTMLInputElement).value) / 1000;
				dragFraction = null;
				tracking = true;
				await engine?.goToFraction(value);
			}}
		/>
		<span class="pct" aria-live="off">{percentText}</span>
	</footer>
</div>

<style>
	.reader {
		position: fixed;
		inset: 0 0 var(--miniplayer-h, 0px) 0;
		z-index: 20;
		display: flex;
		flex-direction: column;
		background: var(--reader-bg, var(--bg));
		color: var(--reader-fg, var(--text));
	}

	.bar {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.4rem clamp(0.6rem, 3vw, 1.25rem);
		background: color-mix(in srgb, var(--reader-bg) 92%, var(--reader-fg));
		flex: 0 0 auto;
	}

	.bar.top {
		padding-top: calc(0.4rem + env(safe-area-inset-top, 0px));
		border-bottom: 1px solid color-mix(in srgb, var(--reader-fg) 15%, transparent);
	}

	.bar.bottom {
		padding-bottom: calc(0.4rem + env(safe-area-inset-bottom, 0px));
		border-top: 1px solid color-mix(in srgb, var(--reader-fg) 15%, transparent);
	}

	.bar[hidden] {
		display: none;
	}

	.back {
		color: var(--reader-link);
		text-decoration: none;
		font-size: 1.4rem;
		line-height: 1;
		padding: 0.2rem 0.5rem;
	}

	.title {
		flex: 1;
		margin: 0;
		font-size: 1rem;
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.stage {
		position: relative;
		flex: 1 1 auto;
		min-height: 0;
	}

	.host {
		position: absolute;
		inset: 0;
	}

	.center {
		position: absolute;
		inset: 0;
		display: grid;
		place-content: center;
		justify-items: center;
		gap: 0.75rem;
		text-align: center;
		padding: 1rem;
		margin: 0;
	}

	.banner {
		position: absolute;
		left: 50%;
		bottom: 1rem;
		transform: translateX(-50%);
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		justify-content: center;
		max-width: calc(100% - 2rem);
		padding: 0.5rem 0.9rem;
		border-radius: 10px;
		background: var(--surface);
		color: var(--text);
		border: 1px solid var(--border);
		box-shadow: 0 4px 16px rgb(0 0 0 / 0.2);
		z-index: 3;
	}

	.panel {
		position: absolute;
		top: 0;
		right: 0;
		bottom: 0;
		width: min(22rem, 100%);
		overflow-y: auto;
		padding: 0.75rem 1rem;
		background: var(--surface);
		color: var(--text);
		border-left: 1px solid var(--border);
		box-shadow: -4px 0 16px rgb(0 0 0 / 0.15);
		z-index: 2;
	}

	.panel ul {
		list-style: none;
		margin: 0;
		padding: 0 0 0 calc(var(--depth, 0) * 0.9rem);
	}

	.panel li button {
		display: block;
		width: 100%;
		text-align: left;
		padding: 0.4rem 0.5rem;
		border: 0;
		border-radius: 6px;
		background: transparent;
		color: var(--text);
		cursor: pointer;
	}

	.panel li button:hover,
	.panel li button.current {
		background: var(--bg);
	}

	.panel li button.current {
		font-weight: 600;
		box-shadow: inset 3px 0 var(--accent);
	}

	.settings {
		display: grid;
		gap: 1rem;
		align-content: start;
	}

	.group {
		display: grid;
		gap: 0.35rem;
	}

	.label {
		font-size: 0.85rem;
		color: var(--muted);
	}

	.seg {
		display: flex;
		border: 1px solid var(--border);
		border-radius: 8px;
		overflow: hidden;
	}

	.seg button {
		flex: 1;
		padding: 0.45rem 0.5rem;
		border: 0;
		background: transparent;
		color: var(--text);
		text-transform: capitalize;
		cursor: pointer;
	}

	.seg button + button {
		border-left: 1px solid var(--border);
	}

	.seg button[aria-pressed='true'] {
		background: var(--accent);
		color: var(--accent-text);
	}

	.seg button:disabled {
		opacity: 0.4;
		cursor: default;
	}

	.where {
		flex: 0 1 30%;
		min-width: 0;
		font-size: 0.8rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		opacity: 0.8;
	}

	.bottom input {
		flex: 1;
		min-width: 0;
		accent-color: var(--reader-link);
	}

	.pct {
		min-width: 3rem;
		text-align: right;
		font-variant-numeric: tabular-nums;
		font-size: 0.85rem;
	}

	@media (max-width: 30rem) {
		.where {
			display: none;
		}
	}
</style>
