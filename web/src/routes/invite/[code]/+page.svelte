<script lang="ts">
	// An invite link (ADR 0021): create the one account it is good for. Open to visitors without
	// an account (`guardRedirect`).
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import AuthForm from '../../../lib/components/AuthForm.svelte';
	import { ApiError } from '../../../lib/api/client';
	import { appInviteLink, checkInvite } from '../../../lib/api/invites';
	import type { Credentials } from '../../../lib/api/auth';
	import { errorMessage } from '../../../lib/format';
	import { session, signOut, signUpWithInvite } from '../../../lib/session.svelte';

	const code = $derived(page.params.code ?? '');

	let phase = $state<'checking' | 'open' | 'invalid' | 'failed' | 'done'>('checking');
	let problem = $state<string | null>(null);

	async function check() {
		phase = 'checking';
		try {
			await checkInvite(code);
			phase = 'open';
		} catch (e) {
			if (e instanceof ApiError && e.status === 404) {
				phase = 'invalid';
			} else {
				problem = errorMessage(e);
				phase = 'failed';
			}
		}
	}

	onMount(() => void check());

	async function submit(credentials: Credentials) {
		try {
			await signUpWithInvite({ ...credentials, code });
		} catch (e) {
			// Used or expired while the form was open.
			if (e instanceof ApiError && e.status === 404) {
				phase = 'invalid';
				return;
			}
			throw e;
		}
		// Before anything is drawn for a signed-in visitor.
		phase = 'done';
		await goto(resolve('/'), { replaceState: true });
	}
</script>

<svelte:head>
	<title>Invitation · moreader</title>
	<meta name="referrer" content="no-referrer" />
</svelte:head>

{#snippet openInApp()}
	<p class="muted app">
		On an Android phone with the moreader app?
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the app's own scheme -->
		<a href={appInviteLink(page.url.origin, code)}>Open in the app</a>
	</p>
{/snippet}

{#if phase === 'done'}
	<p class="muted center" role="status">Signing in…</p>
{:else if phase === 'checking'}
	<p class="muted center" role="status">Checking the invite…</p>
{:else if phase === 'invalid'}
	<div class="card box">
		<h1>Invitation</h1>
		<p role="alert" class="alert">This invite link is not valid any more.</p>
		<p class="muted">
			An invite works once and for a limited time. Ask the person who sent it for a new one.
		</p>
		<p class="muted">
			Already made your account with it? <a href={resolve('/login')}>Sign in</a>.
		</p>
		<p><a href={resolve('/')}>Go to moreader</a></p>
	</div>
{:else if phase === 'failed'}
	<div class="card box">
		<h1>Invitation</h1>
		<p role="alert" class="alert">{problem}</p>
		<button class="btn" type="button" onclick={check}>Try again</button>
	</div>
{:else if session.user}
	<div class="card box">
		<h1>Invitation</h1>
		<p>
			You are signed in as <strong>{session.user.username}</strong>. Log out to create a new account
			with this link.
		</p>
		<button class="btn" type="button" onclick={() => signOut()}>Log out</button>
	</div>
{:else}
	<AuthForm
		title="Create your moreader account"
		submitLabel="Create account"
		newPassword
		confirmPassword
		footer={openInApp}
		onsubmit={submit}
		describe={errorMessage}
	/>
{/if}

<style>
	.box {
		display: grid;
		gap: 0.9rem;
		max-width: 24rem;
		margin: 2rem auto;
	}

	.box h1,
	.box p,
	.app {
		margin: 0;
	}

	.center {
		text-align: center;
	}
</style>
