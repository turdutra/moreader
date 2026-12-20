<script lang="ts">
	import '../app.css';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import { onMount } from 'svelte';
	import MiniPlayer from '../lib/components/MiniPlayer.svelte';
	import UserMenu from '../lib/components/UserMenu.svelte';
	import { closePlayer, player } from '../lib/player/player.svelte';
	import { guardRedirect } from '../lib/url';
	import { inbox, refreshInboxCount } from '../lib/inbox.svelte';
	import { organisationOn, resetFolders } from '../lib/organise/folders.svelte';
	import { loadSession, session, startSession } from '../lib/session.svelte';
	import { initTheme } from '../lib/theme.svelte';

	let { children } = $props();

	// Apply the saved light/dark choice before anything is drawn (no inline script: ADR 0009).
	initTheme();

	onMount(startSession);

	const isAdmin = $derived(session.user?.role === 'admin');
	/** Folders exist on this server (ADR 0014). */
	const folders = $derived(organisationOn());

	// Where this visitor must go instead of the current page (null: stay).
	const redirect = $derived(
		session.phase === 'ready'
			? guardRedirect(
					page.url.pathname,
					{
						setupRequired: session.info?.setup_required ?? false,
						loggedIn: session.user !== null,
						isAdmin
					},
					session.loggedOut ? '/' : page.url.pathname + page.url.search,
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

	const bare = $derived(session.user === null);

	// Signing out (or an expired session) stops the audio: the next person must not hear it.
	$effect(() => {
		if (session.phase === 'ready' && session.user === null && player.itemId !== null) {
			void closePlayer();
		}
	});

	// The next person to sign in must not see the folder list of the last one.
	$effect(() => {
		if (session.phase === 'ready' && session.user === null) resetFolders();
	});

	// The badge of the Inbox: asked again whenever an admin goes to another page.
	$effect(() => {
		void page.url.pathname;
		if (isAdmin) void refreshInboxCount();
	});
</script>

<svelte:head>
	<title>moreader</title>
</svelte:head>

{#if session.phase === 'loading'}
	<p class="status" role="status">Connecting…</p>
{:else if session.phase === 'error'}
	<div class="status">
		<p class="error" role="alert">Cannot reach the server: {session.error}</p>
		<button class="btn" onclick={() => loadSession()}>Try again</button>
	</div>
{:else if redirect}
	<p class="status" role="status">Redirecting…</p>
{:else}
	<header>
		<a class="brand" href={resolve('/')}>
			<img src="/logo.png" alt="" width="30" height="30" />
			<span class="wordmark">moreader</span>
		</a>
		{#if !bare && session.user}
			<nav aria-label="Main">
				<a href={resolve('/')} aria-current={page.url.pathname === '/' ? 'page' : undefined}>
					Library
				</a>
				<a
					href={resolve('/series')}
					aria-current={page.url.pathname.startsWith('/series') ? 'page' : undefined}
				>
					Series
				</a>
				{#if folders}
					<a
						href={resolve('/folders')}
						aria-current={page.url.pathname.startsWith('/folders') ? 'page' : undefined}
					>
						Folders
					</a>
				{/if}
				<a
					href={resolve('/history')}
					aria-current={page.url.pathname === '/history' ? 'page' : undefined}
				>
					History
				</a>
				<a
					href={resolve('/stats')}
					aria-current={page.url.pathname === '/stats' ? 'page' : undefined}
				>
					Stats
				</a>
				{#if isAdmin}
					<a
						href={resolve('/inbox')}
						aria-current={page.url.pathname === '/inbox' ? 'page' : undefined}
					>
						Inbox
						{#if inbox.count > 0}
							<span class="badge" aria-label="{inbox.count} to review">{inbox.count}</span>
						{/if}
					</a>
					<a
						href={resolve('/admin')}
						aria-current={page.url.pathname === '/admin' ? 'page' : undefined}
					>
						Admin
					</a>
				{/if}
			</nav>
			<UserMenu user={session.user} />
		{/if}
	</header>

	<main>
		{@render children()}
	</main>

	{#if session.user && player.itemId !== null}
		<MiniPlayer />
	{/if}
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

	.badge {
		display: inline-block;
		min-width: 1.35rem;
		padding: 0 0.4rem;
		margin-left: 0.2rem;
		border-radius: 999px;
		background: var(--accent);
		color: var(--accent-text);
		font-size: 0.75rem;
		font-weight: 700;
		line-height: 1.35rem;
		text-align: center;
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
