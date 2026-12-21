<script lang="ts">
	// Admin: react to a forgotten password or a lost device of another user. The form is the
	// confirmation: nothing happens before its button is pressed.
	import { resetUserPassword, signOutUser, type SignedOut } from '../api/admin';
	import { errorMessage } from '../format';
	import { temporaryPassword } from '../temporaryPassword';

	interface Props {
		user: { id: number; username: string };
		action: 'reset' | 'sign-out';
		onclose: () => void;
	}

	let { user, action, onclose }: Props = $props();

	let generate = $state(true);
	let password = $state('');
	let revokeApps = $state(false);
	let busy = $state(false);
	let error = $state<string | null>(null);
	let done = $state<SignedOut | null>(null);
	/** A generated password, shown once: closing the panel forgets it. */
	let temporary = $state<string | null>(null);
	let copied = $state(false);

	const count = (n: number, what: string) => `${n} ${what}${n === 1 ? '' : 's'}`;

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			if (action === 'reset') {
				const next = generate ? temporaryPassword() : password;
				done = await resetUserPassword(user.id, {
					password: next,
					revoke_app_passwords: revokeApps
				});
				temporary = generate ? next : null;
				password = '';
			} else {
				done = await signOutUser(user.id, { revoke_app_passwords: revokeApps });
			}
		} catch (e) {
			error = errorMessage(e);
		} finally {
			busy = false;
		}
	}

	async function copy(text: string) {
		try {
			await navigator.clipboard.writeText(text);
			copied = true;
		} catch {
			copied = false; // selectable text: copy it by hand
		}
	}
</script>

{#if done}
	<div class="panel" role="status">
		<p>
			{action === 'reset'
				? `The password of ${user.username} was changed.`
				: `${user.username} was signed out.`}
			Ended {count(done.sessions, 'session')}{done.app_passwords > 0
				? ` and revoked ${count(done.app_passwords, 'app password')}`
				: ''}.
		</p>
		{#if temporary}
			<p>
				<strong>Temporary password</strong> (shown only once):
				<code class="secret">{temporary}</code>
			</p>
			<p class="muted small">Ask them to change it in Settings after signing in.</p>
		{/if}
		<div class="row">
			{#if temporary}
				<button class="btn secondary small" type="button" onclick={() => copy(temporary!)}>
					{copied ? 'Copied' : 'Copy password'}
				</button>
			{/if}
			<button class="btn secondary small" type="button" onclick={() => onclose()}>Done</button>
		</div>
	</div>
{:else}
	<form
		class="panel"
		onsubmit={submit}
		aria-label={action === 'reset'
			? `Reset the password of ${user.username}`
			: `Sign out all devices of ${user.username}`}
	>
		<p>
			{action === 'reset'
				? `Set a new password for ${user.username} and sign them out on every device?`
				: `Sign ${user.username} out on every device?`}
		</p>
		{#if action === 'reset'}
			<label class="check">
				<input type="checkbox" bind:checked={generate} />
				Generate a temporary password
			</label>
			{#if !generate}
				<label class="field">
					New password
					<input
						type="password"
						autocomplete="new-password"
						minlength="8"
						required
						bind:value={password}
					/>
				</label>
			{/if}
		{/if}
		<label class="check">
			<input type="checkbox" bind:checked={revokeApps} />
			Also revoke their app passwords (OPDS, KOReader)
		</label>
		<div class="row">
			<button class="btn danger small" type="submit" disabled={busy}>
				{action === 'reset' ? 'Reset password' : 'Sign out'}
			</button>
			<button class="btn secondary small" type="button" onclick={() => onclose()}>Cancel</button>
		</div>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
	</form>
{/if}

<style>
	.panel {
		display: grid;
		gap: 0.6rem;
		padding: 0.75rem 1rem;
		border: 1px solid var(--border);
		border-radius: 0.5rem;
	}

	p {
		margin: 0;
	}

	.check {
		display: flex;
		gap: 0.5rem;
		align-items: center;
	}

	.field {
		max-width: 24rem;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.small {
		font-size: 0.85rem;
	}

	.secret {
		font-size: 1.15rem;
		letter-spacing: 0.05em;
		user-select: all;
		overflow-wrap: anywhere;
	}
</style>
