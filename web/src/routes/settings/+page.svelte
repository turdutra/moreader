<script lang="ts">
	import { onMount } from 'svelte';
	import AppPasswords from '../../lib/components/AppPasswords.svelte';
	import EreadersSettings from '../../lib/components/EreadersSettings.svelte';
	import HiddenBooks from '../../lib/components/HiddenBooks.svelte';
	import LibrariesSettings from '../../lib/components/LibrariesSettings.svelte';
	import { sendToEreaderEnabled } from '../../lib/api/organise';
	import { organisationOn } from '../../lib/organise/folders.svelte';
	import ThemePicker from '../../lib/components/ThemePicker.svelte';
	import ReadingSettings from '../../lib/components/ReadingSettings.svelte';
	import { reader2Supported } from '../../lib/api/reader2';
	import {
		changePassword,
		deleteDevice,
		listDevices,
		signOutDevices,
		type DeviceInfo
	} from '../../lib/api/auth';
	import { errorMessage, formatTimestamp, passwordErrorMessage } from '../../lib/format';
	import { session, signOutEverywhere } from '../../lib/session.svelte';

	let current = $state('');
	let next = $state('');
	let confirm = $state('');
	let busy = $state(false);
	let passwordError = $state<string | null>(null);
	let passwordDone = $state(false);

	let devices = $state<DeviceInfo[]>([]);
	let devicesError = $state<string | null>(null);
	let devicesLoading = $state(true);
	let removing = $state<number | null>(null);
	/** Which "sign out many" button waits for its confirmation. */
	let confirming = $state<'others' | 'all' | null>(null);
	let signingOut = $state(false);

	const organise = $derived(organisationOn());
	const sendEnabled = $derived(organise && sendToEreaderEnabled(session.info));

	const mismatch = $derived(confirm !== '' && confirm !== next);

	async function loadDevices() {
		try {
			devices = await listDevices();
			devicesError = null;
		} catch (e) {
			devicesError = errorMessage(e);
		} finally {
			devicesLoading = false;
		}
	}

	onMount(loadDevices);

	async function submitPassword(event: SubmitEvent) {
		event.preventDefault();
		passwordDone = false;
		passwordError = null;
		if (next !== confirm) {
			passwordError = 'The new passwords do not match.';
			return;
		}
		busy = true;
		try {
			await changePassword(current, next);
			current = next = confirm = '';
			passwordDone = true;
			await loadDevices(); // the server signed the other sessions out
		} catch (e) {
			passwordError = passwordErrorMessage(e);
		} finally {
			busy = false;
		}
	}

	async function signOutMany(which: 'others' | 'all') {
		signingOut = true;
		devicesError = null;
		try {
			if (which === 'all') {
				await signOutEverywhere(); // the layout then goes to /login
				return;
			}
			await signOutDevices(true);
			await loadDevices();
		} catch (e) {
			devicesError = errorMessage(e);
		} finally {
			signingOut = false;
			confirming = null;
		}
	}

	async function remove(device: DeviceInfo) {
		removing = device.id;
		devicesError = null;
		try {
			await deleteDevice(device.id);
			await loadDevices();
		} catch (e) {
			devicesError = errorMessage(e);
		} finally {
			removing = null;
		}
	}
</script>

<svelte:head>
	<title>Settings · moreader</title>
</svelte:head>

<h1>Settings</h1>
<p class="muted">Signed in as <strong>{session.user?.username}</strong>.</p>

<section class="card">
	<h2>Appearance</h2>
	<p class="muted">Light, dark, or follow the system. Saved on this device only.</p>
	<ThemePicker />
</section>

{#if reader2Supported(session.info)}<ReadingSettings />{/if}

<section class="card">
	<h2>Change password</h2>
	<form onsubmit={submitPassword}>
		<label class="field">
			Current password
			<input type="password" autocomplete="current-password" required bind:value={current} />
		</label>
		<label class="field">
			New password
			<input type="password" autocomplete="new-password" minlength="8" required bind:value={next} />
			<span class="hint">
				At least 8 characters. Your other devices are signed out; app passwords keep working.
			</span>
		</label>
		<label class="field">
			Repeat the new password
			<input
				type="password"
				autocomplete="new-password"
				required
				aria-invalid={mismatch}
				bind:value={confirm}
			/>
		</label>
		{#if mismatch}<p class="alert" role="alert">The new passwords do not match.</p>{/if}
		<div>
			<button class="btn" type="submit" disabled={busy || mismatch}>Change password</button>
		</div>
		{#if passwordError}<p class="alert" role="alert">{passwordError}</p>{/if}
		{#if passwordDone}<p class="alert ok" role="status">Password changed.</p>{/if}
	</form>
</section>

<section class="card">
	<h2>My devices</h2>
	<p class="muted">
		Every browser or app you signed in with. Remove one to sign it out. To end this session, use
		“Log out” in the menu.
	</p>
	{#if devicesError}<p class="alert" role="alert">{devicesError}</p>{/if}
	{#if devicesLoading}
		<p class="muted" role="status">Loading…</p>
	{:else}
		<ul class="devices">
			{#each devices as device (device.id)}
				<li>
					<div class="what">
						<strong>{device.name}</strong>
						{#if device.current}<span class="badge">this device</span>{/if}
						<div class="muted small">
							Last seen {formatTimestamp(device.last_seen)} · signed in
							{formatTimestamp(device.created_at)}
						</div>
					</div>
					<button
						class="btn secondary small"
						disabled={device.current || removing === device.id}
						title={device.current ? 'This is the session you are using' : undefined}
						onclick={() => remove(device)}
					>
						Remove<span class="visually-hidden"> {device.name}</span>
					</button>
				</li>
			{/each}
		</ul>
		{#if confirming}
			<div class="row" role="group" aria-label="Confirm signing out">
				<span>
					{confirming === 'all'
						? 'Sign out every device, this one too?'
						: 'Sign out every device except this one?'}
					App passwords keep working.
				</span>
				<button
					class="btn danger small"
					type="button"
					disabled={signingOut}
					onclick={() => signOutMany(confirming!)}
				>
					Sign out
				</button>
				<button class="btn secondary small" type="button" onclick={() => (confirming = null)}>
					Cancel
				</button>
			</div>
		{:else}
			<div class="row">
				<button
					class="btn secondary small"
					type="button"
					disabled={devices.every((d) => d.current)}
					onclick={() => (confirming = 'others')}
				>
					Sign out other devices
				</button>
				<button class="btn secondary small" type="button" onclick={() => (confirming = 'all')}>
					Sign out everywhere
				</button>
			</div>
		{/if}
	{/if}
</section>

<LibrariesSettings />

{#if organise}<HiddenBooks />{/if}

{#if sendEnabled}<EreadersSettings />{/if}

<AppPasswords />

<style>
	form {
		display: grid;
		gap: 0.9rem;
		max-width: 24rem;
	}

	.hint {
		font-size: 0.8rem;
	}

	.devices {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	.devices li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1rem;
		align-items: center;
		justify-content: space-between;
		padding: 0.6rem 0;
	}

	.devices li + li {
		border-top: 1px solid var(--border);
	}

	.small {
		font-size: 0.85rem;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		margin-top: 0.75rem;
	}

	.badge {
		margin-left: 0.4rem;
		padding: 0 0.5rem;
		border: 1px solid var(--ok);
		border-radius: var(--radius-pill);
		color: var(--ok);
		font-size: 0.72rem;
		font-weight: 600;
		text-transform: uppercase;
	}
</style>
