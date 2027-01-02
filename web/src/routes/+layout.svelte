<script lang="ts">
	import '../app.css';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import ClipToast from '../lib/components/ClipToast.svelte';
	import Lazy from '../lib/components/Lazy.svelte';
	import UserMenu from '../lib/components/UserMenu.svelte';
	import { t } from '../lib/i18n/index.svelte';
	import { needsSetup } from '../lib/account.svelte';
	import { applied } from '../lib/library/applied.svelte';
	import { withoutFilters } from '../lib/library/filters';
	import { viewMemory } from '../lib/library/view';
	import { closePlayer, player } from '../lib/player/player.svelte';
	import { clearMarks as clearPlayMarks } from '../lib/player/playerStore';
	import { guardRedirect } from '../lib/url';
	import { resetFolders } from '../lib/organise/folders.svelte';
	import { loadSession, session, startSession } from '../lib/session.svelte';
	import { initTheme } from '../lib/theme.svelte';

	let { children } = $props();

	// Apply the saved light/dark choice before anything is drawn (no inline script: ADR 0009).
	initTheme();

	onMount(startSession);

	const isAdmin = $derived(session.user?.role === 'admin');
	/** Books, series and a book's own pages are all the Library (ADR 0023). */
	const inLibrary = $derived(/^\/($|series(\/|$)|folders(\/|$)|works\/)/.test(page.url.pathname));
	const inJournal = $derived(/^\/journal(\/|$)/.test(page.url.pathname));
	// The Library link goes back to the view (and search) you left (ADR 0023).
	const libraryLink = $derived.by(() => {
		void page.url;
		return viewMemory.href(applied.filters);
	});
	let headerHeight = $state(0);

	// Where this visitor must go instead of the current page (null: stay).
	const redirect = $derived(
		session.phase === 'ready'
			? guardRedirect(
					page.url.pathname,
					{
						setupRequired: session.info?.setup_required ?? false,
						loggedIn: session.user !== null,
						isAdmin,
						needsSetup: needsSetup()
					},
					session.loggedOut
						? '/'
						: session.expired
							? withoutFilters(page.url.pathname + page.url.search)
							: page.url.pathname + page.url.search,
					page.url.searchParams.get('next')
				)
			: null
	);

	$effect(() => {
		if (redirect) {
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- already a site path
			void goto(redirect, { replace: true });
		}
	});

	// The first-login setup is one screen with no way around it but its own buttons.
	const bare = $derived(session.user === null || page.url.pathname === '/welcome');

	// Phones: the sections sit behind a menu button instead of a row that scrolls sideways.
	let menuOpen = $state(false);
	let headerEl: HTMLElement | undefined = $state();

	// Any navigation (a section link, the logo, a link in the page) closes the menu.
	$effect(() => {
		void page.url.pathname;
		menuOpen = false;
	});

	function onWindowClick(event: MouseEvent) {
		// composedPath, not target.contains: the tapped icon may already be replaced (☰ becomes ✕).
		if (menuOpen && headerEl && !event.composedPath().includes(headerEl)) menuOpen = false;
	}

	function onWindowKey(event: KeyboardEvent) {
		if (menuOpen && event.key === 'Escape') menuOpen = false;
	}

	// Signing out (or an expired session) stops the audio: the next person must not hear it.
	$effect(() => {
		if (session.phase === 'ready' && session.user === null) {
			if (player.itemId !== null) void closePlayer();
			// After the close, which notes its pause at once.
			clearPlayMarks();
		}
	});

	// The next person to sign in must not see the folder list of the last one.
	$effect(() => {
		if (session.phase === 'ready' && session.user === null) {
			resetFolders();
			viewMemory.clear();
			applied.filters = null;
		}
	});
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKey} />

<svelte:head>
	<title>moreader</title>
</svelte:head>

{#if session.phase === 'loading'}
	<p class="status" role="status">{t('web.layout.connecting')}</p>
{:else if session.phase === 'error'}
	<div class="status">
		<p class="error" role="alert">{t('web.layout.cannotReach', { error: session.error ?? '' })}</p>
		<button class="btn" onclick={() => loadSession()}>{t('common.retry')}</button>
	</div>
{:else if redirect}
	<p class="status" role="status">{t('web.layout.redirecting')}</p>
{:else}
	<header bind:this={headerEl} bind:offsetHeight={headerHeight}>
		{#if !bare && session.user}
			<button
				type="button"
				class="menu-toggle"
				aria-label={t('web.nav.menu')}
				aria-expanded={menuOpen}
				aria-controls="main-nav"
				onclick={() => (menuOpen = !menuOpen)}
			>
				<svg viewBox="0 0 24 24" width="24" height="24" aria-hidden="true">
					{#if menuOpen}
						<path d="M6 6l12 12M18 6L6 18" />
					{:else}
						<path d="M4 7h16M4 12h16M4 17h16" />
					{/if}
				</svg>
			</button>
		{/if}
		<a class="brand" href={resolve('/')}>
			<img
				src="/favicon-64.png"
				srcset="/favicon-64.png 2x, /logo.png 3x"
				alt=""
				width="30"
				height="30"
			/>
			<span class="wordmark">moreader</span>
		</a>
		{#if !bare && session.user}
			<nav id="main-nav" aria-label={t('web.nav.main')} class={{ open: menuOpen }}>
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an in-app path -->
				<a href={libraryLink} aria-current={inLibrary ? 'page' : undefined}>
					{t('common.library')}
				</a>
				<a href={resolve('/journal')} aria-current={inJournal ? 'page' : undefined}>
					{t('web.nav.journal')}
				</a>
				{#if isAdmin}
					<a
						href={resolve('/admin')}
						aria-current={page.url.pathname.startsWith(resolve('/admin')) ? 'page' : undefined}
					>
						{t('common.admin')}
					</a>
				{/if}
			</nav>
			<div class="user"><UserMenu user={session.user} /></div>
		{/if}
	</header>

	<main style:--header-h="{headerHeight}px">
		{@render children()}
	</main>

	{#if session.user && player.itemId !== null}
		<Lazy load={() => import('../lib/components/MiniPlayer.svelte')} props={{}} />
	{/if}
	{#if session.user}<ClipToast />{/if}
{/if}

<style>
	header {
		display: flex;
		align-items: center;
		gap: 1.25rem;
		padding: 0.6rem clamp(1rem, 4vw, 2rem);
		background: var(--surface);
		border-bottom: 1px solid var(--border);
		position: sticky;
		top: 0;
		z-index: 10;
		flex-wrap: wrap;
		row-gap: 0.35rem;
	}

	.brand {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		color: var(--text);
		text-decoration: none;
	}

	.brand img {
		display: block;
		height: 30px;
		width: auto;
	}

	.wordmark {
		font-family: var(--font-heading);
		font-size: 1.375rem;
		line-height: 1;
	}

	nav {
		display: flex;
		gap: 1rem;
		flex: 1;
		min-width: 0;
	}

	nav a {
		white-space: nowrap;
	}

	.user {
		margin-left: auto;
	}

	.menu-toggle {
		display: none;
		align-items: center;
		justify-content: center;
		width: 2.5rem;
		height: 2.5rem;
		margin: -0.25rem 0 -0.25rem -0.5rem;
		padding: 0;
		border: none;
		border-radius: var(--radius-sm);
		background: none;
		color: var(--text);
		cursor: pointer;
	}

	.menu-toggle:hover {
		background: var(--accent-soft);
	}

	.menu-toggle svg {
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
	}

	/* Phones: the sections open from a menu button as a list under the header, so the header is one
	   row that never makes the page wider than the screen. */
	@media (max-width: 720px) {
		header {
			gap: 0.75rem;
			flex-wrap: nowrap;
		}

		.menu-toggle {
			display: inline-flex;
		}

		nav {
			display: none;
			position: absolute;
			top: 100%;
			left: 0;
			right: 0;
			flex-direction: column;
			gap: 0;
			padding: 0.25rem 0;
			background: var(--surface);
			border-bottom: 1px solid var(--border);
			box-shadow: var(--shadow-md);
		}

		nav.open {
			display: flex;
		}

		nav a {
			padding: 0.8rem clamp(1rem, 4vw, 2rem);
			border-bottom: none;
			border-left: 3px solid transparent;
		}

		nav a[aria-current='page'] {
			border-left-color: var(--accent);
			background: var(--accent-soft);
		}
	}

	nav a {
		text-decoration: none;
		color: var(--muted);
		padding: 0.25rem 0;
		border-bottom: 2px solid transparent;
	}

	nav a:hover,
	nav a[aria-current='page'] {
		color: var(--text);
	}

	nav a[aria-current='page'] {
		border-bottom-color: var(--accent);
	}

	main {
		max-width: 72rem;
		margin: 0 auto;
		/* Room for the player bar, when there is one. */
		padding: clamp(1rem, 4vw, 2rem);
		padding-bottom: calc(clamp(1rem, 4vw, 2rem) + var(--miniplayer-h, 0px));
	}

	.status {
		display: grid;
		justify-items: center;
		gap: 1rem;
		margin: 4rem 1rem;
		color: var(--muted);
	}

	.error {
		color: var(--danger);
		margin: 0;
	}
</style>
