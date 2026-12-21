<script lang="ts">
	// The form shared by /login, /setup and /invite: username + password, a busy state and a
	// message.
	import { onDestroy, type Snippet } from 'svelte';
	import type { Credentials } from '../api/auth';
	import { ApiError } from '../api/client';
	import { t } from '../i18n/index.svelte';

	interface Props {
		title: string;
		submitLabel: string;
		intro?: string;
		newPassword?: boolean;
		/** Ask for the first-run setup code too. */
		setupCode?: boolean;
		/** Ask for the new password twice. */
		confirmPassword?: boolean;
		/** Shown under the form. */
		footer?: Snippet;
		/** `setupCode` is empty unless the form asks for it. */
		onsubmit: (credentials: Credentials, setupCode: string) => Promise<void>;
		describe: (error: unknown) => string;
	}

	let {
		title,
		submitLabel,
		intro,
		newPassword = false,
		setupCode = false,
		confirmPassword = false,
		footer,
		onsubmit,
		describe
	}: Props = $props();

	let code = $state('');

	let username = $state('');
	let password = $state('');
	let again = $state('');
	let busy = $state(false);
	let message = $state<string | null>(null);
	// Seconds left before a rate-limited form may be sent again (429/503 with Retry-After).
	let wait = $state(0);
	let timer: ReturnType<typeof setInterval> | undefined;

	function startWait(seconds: number) {
		clearInterval(timer);
		wait = Math.ceil(seconds);
		timer = setInterval(() => {
			wait -= 1;
			if (wait <= 0) {
				wait = 0;
				clearInterval(timer);
			}
		}, 1000);
	}

	onDestroy(() => clearInterval(timer));

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (confirmPassword && password !== again) {
			message = t('common.passwordMismatch');
			return;
		}
		busy = true;
		message = null;
		try {
			await onsubmit({ username: username.trim(), password }, code.trim());
		} catch (e) {
			message = describe(e);
			if (e instanceof ApiError && e.retryAfter !== null && e.retryAfter > 0) {
				startWait(e.retryAfter);
			}
		} finally {
			busy = false;
		}
	}
</script>

<form class="card" onsubmit={submit}>
	<h1>{title}</h1>
	{#if intro}<p class="muted intro">{intro}</p>{/if}
	{#if setupCode}
		<label class="field">
			{t('web.auth.setupCode')}
			<input
				name="setup_code"
				autocomplete="off"
				autocapitalize="characters"
				spellcheck="false"
				placeholder="XXXX-XXXX-XXXX"
				required
				bind:value={code}
			/>
			<span class="hint">
				{t('web.auth.codeHint1')}<code>docker logs moreader</code>{t('web.auth.codeHint2')}
				<code>setup-code.txt</code>
				{t('web.auth.codeHint3')}
			</span>
		</label>
	{/if}
	<label class="field">
		{t('common.username')}
		<input name="username" autocomplete="username" required bind:value={username} />
	</label>
	<label class="field">
		{t('common.password')}
		<input
			name="password"
			type="password"
			autocomplete={newPassword ? 'new-password' : 'current-password'}
			minlength={newPassword ? 8 : undefined}
			required
			bind:value={password}
		/>
		{#if newPassword}<span class="hint">{t('common.passwordHint')}</span>{/if}
	</label>
	{#if confirmPassword}
		<label class="field">
			{t('web.auth.confirm')}
			<input
				name="password_again"
				type="password"
				autocomplete="new-password"
				required
				bind:value={again}
			/>
		</label>
	{/if}
	<button class="btn" type="submit" disabled={busy || wait > 0}>
		{wait > 0 ? t('web.auth.wait', { label: submitLabel, seconds: wait }) : submitLabel}
	</button>
	{#if message}
		<p class="alert" role="alert">{message}</p>
	{/if}
	{@render footer?.()}
</form>

<style>
	form {
		display: grid;
		gap: 0.9rem;
		max-width: 24rem;
		margin: 2rem auto;
	}

	h1 {
		margin: 0;
	}

	.intro {
		margin: 0;
	}

	.hint {
		font-size: 0.8rem;
	}
</style>
