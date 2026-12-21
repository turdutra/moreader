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
	import { t } from '../../../lib/i18n/index.svelte';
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
	<title>{t('web.pageTitle.suffix', { page: t('web.invite.title') })}</title>
	<meta name="referrer" content="no-referrer" />
</svelte:head>

{#snippet openInApp()}
	<p class="muted app">
		{t('web.invite.onPhone')}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the app's own scheme -->
		<a href={appInviteLink(page.url.origin, code)}>{t('web.invite.openInApp')}</a>
	</p>
{/snippet}

{#if phase === 'done'}
	<p class="muted center" role="status">{t('web.invite.signingIn')}</p>
{:else if phase === 'checking'}
	<p class="muted center" role="status">{t('web.invite.checking')}</p>
{:else if phase === 'invalid'}
	<div class="card box">
		<h1>{t('web.invite.title')}</h1>
		<p role="alert" class="alert">{t('web.invite.invalid')}</p>
		<p class="muted">{t('web.invite.invalidBody')}</p>
		<p class="muted">
			{t('web.invite.already')} <a href={resolve('/login')}>{t('common.signIn')}</a>.
		</p>
		<p><a href={resolve('/')}>{t('web.invite.goHome')}</a></p>
	</div>
{:else if phase === 'failed'}
	<div class="card box">
		<h1>{t('web.invite.title')}</h1>
		<p role="alert" class="alert">{problem}</p>
		<button class="btn" type="button" onclick={check}>{t('common.retry')}</button>
	</div>
{:else if session.user}
	<div class="card box">
		<h1>{t('web.invite.title')}</h1>
		<p>
			{t('web.invite.signedInBefore')}
			<strong>{session.user.username}</strong>{t('web.invite.signedInAfter')}
		</p>
		<button class="btn" type="button" onclick={() => signOut()}>{t('web.nav.logOut')}</button>
	</div>
{:else}
	<AuthForm
		title={t('web.invite.createTitle')}
		submitLabel={t('web.auth.createAccount')}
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
