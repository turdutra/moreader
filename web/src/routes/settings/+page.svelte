<script lang="ts">
	import { onMount } from 'svelte';
	import AppPasswords from '../../lib/components/AppPasswords.svelte';
	import EreadersSettings from '../../lib/components/EreadersSettings.svelte';
	import HiddenBooks from '../../lib/components/HiddenBooks.svelte';
	import LibraryDefaults from '../../lib/components/library/LibraryDefaults.svelte';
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
	import LanguagePicker from '../../lib/components/LanguagePicker.svelte';
	import { t } from '../../lib/i18n/index.svelte';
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
			passwordError = t('web.settings.mismatch');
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
	<title>{t('web.pageTitle.suffix', { page: t('common.settings') })}</title>
</svelte:head>

<h1>{t('common.settings')}</h1>
<p class="muted">{t('web.settings.signedInAs')} <strong>{session.user?.username}</strong>.</p>

<section class="card">
	<h2>{t('web.settings.appearance')}</h2>
	<p class="muted">{t('web.settings.appearanceHelp')}</p>
	<ThemePicker />
</section>

<section class="card" aria-labelledby="language-h">
	<h2 id="language-h">{t('common.language')}</h2>
	<p class="muted">{t('web.language.help')}</p>
	<LanguagePicker />
</section>

{#if reader2Supported(session.info)}<ReadingSettings />{/if}

{#if organise}<LibraryDefaults />{/if}

<section class="card">
	<h2>{t('web.settings.changePassword')}</h2>
	<form onsubmit={submitPassword}>
		<label class="field">
			{t('common.currentPassword')}
			<input type="password" autocomplete="current-password" required bind:value={current} />
		</label>
		<label class="field">
			{t('common.newPassword')}
			<input type="password" autocomplete="new-password" minlength="8" required bind:value={next} />
			<span class="hint">{t('web.settings.passwordHelp')}</span>
		</label>
		<label class="field">
			{t('web.settings.repeatPassword')}
			<input
				type="password"
				autocomplete="new-password"
				required
				aria-invalid={mismatch}
				bind:value={confirm}
			/>
		</label>
		{#if mismatch}<p class="alert" role="alert">{t('web.settings.mismatch')}</p>{/if}
		<div>
			<button class="btn" type="submit" disabled={busy || mismatch}>
				{t('web.settings.changePassword')}
			</button>
		</div>
		{#if passwordError}<p class="alert" role="alert">{passwordError}</p>{/if}
		{#if passwordDone}<p class="alert ok" role="status">{t('web.settings.changed')}</p>{/if}
	</form>
</section>

<section class="card">
	<h2>{t('web.settings.devices')}</h2>
	<p class="muted">{t('web.settings.devicesHelp')}</p>
	{#if devicesError}<p class="alert" role="alert">{devicesError}</p>{/if}
	{#if devicesLoading}
		<p class="muted" role="status">{t('common.loading')}</p>
	{:else}
		<ul class="devices">
			{#each devices as device (device.id)}
				<li>
					<div class="what">
						<strong>{device.name}</strong>
						{#if device.current}<span class="badge">{t('web.settings.thisDevice')}</span>{/if}
						<div class="muted small">
							{t('web.settings.lastSeen', {
								seen: formatTimestamp(device.last_seen),
								created: formatTimestamp(device.created_at)
							})}
						</div>
					</div>
					<button
						class="btn secondary small"
						disabled={device.current || removing === device.id}
						title={device.current ? t('web.settings.currentSession') : undefined}
						onclick={() => remove(device)}
					>
						{t('common.remove')}<span class="visually-hidden"> {device.name}</span>
					</button>
				</li>
			{/each}
		</ul>
		{#if confirming}
			<div class="row" role="group" aria-label={t('web.settings.confirmSignOut')}>
				<span>
					{confirming === 'all'
						? t('web.settings.signOutAllQuestion')
						: t('web.settings.signOutOthersQuestion')}
					{t('web.settings.appsKeep')}
				</span>
				<button
					class="btn danger small"
					type="button"
					disabled={signingOut}
					onclick={() => signOutMany(confirming!)}
				>
					{t('common.signOut')}
				</button>
				<button class="btn secondary small" type="button" onclick={() => (confirming = null)}>
					{t('common.cancel')}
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
					{t('web.settings.signOutOthers')}
				</button>
				<button class="btn secondary small" type="button" onclick={() => (confirming = 'all')}>
					{t('web.settings.signOutEverywhere')}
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
