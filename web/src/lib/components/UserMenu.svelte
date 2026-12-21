<script lang="ts">
	import { resolve } from '$app/paths';
	import type { UserInfo } from '../api/auth';
	import { t } from '../i18n/index.svelte';
	import { signOut } from '../session.svelte';

	let { user }: { user: UserInfo } = $props();

	let open = $state(false);
	let root: HTMLElement | undefined = $state();
	let trigger: HTMLButtonElement | undefined = $state();

	function close(refocus = false) {
		open = false;
		if (refocus) trigger?.focus();
	}

	function onWindowClick(event: MouseEvent) {
		if (open && root && !root.contains(event.target as Node)) close();
	}

	function onWindowKeydown(event: KeyboardEvent) {
		if (open && event.key === 'Escape') close(true);
	}

	async function logOut() {
		close();
		await signOut(); // the layout then sends the visitor to /login
	}
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

<div class="menu" bind:this={root}>
	<button
		bind:this={trigger}
		class="trigger"
		aria-haspopup="menu"
		aria-expanded={open}
		onclick={() => (open = !open)}
	>
		<span class="avatar" aria-hidden="true">{user.username.slice(0, 1).toUpperCase()}</span>
		<span class="name">{user.username}</span>
	</button>
	{#if open}
		<ul role="menu">
			<li role="none">
				<a role="menuitem" href={resolve('/settings')} onclick={() => close()}>
					{t('common.settings')}
				</a>
			</li>
			<li role="none">
				<button role="menuitem" onclick={logOut}>{t('web.nav.logOut')}</button>
			</li>
		</ul>
	{/if}
</div>

<style>
	.menu {
		position: relative;
	}

	.trigger {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.25rem 0.5rem;
		border: 1px solid var(--border);
		border-radius: 999px;
		background: transparent;
		color: var(--text);
		cursor: pointer;
	}

	.avatar {
		display: grid;
		place-items: center;
		width: 1.75rem;
		height: 1.75rem;
		border-radius: 50%;
		background: var(--accent);
		color: var(--accent-text);
		font-weight: 700;
		font-size: 0.85rem;
	}

	.name {
		max-width: 8rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	@media (max-width: 30rem) {
		.name {
			display: none;
		}
	}

	ul {
		position: absolute;
		right: 0;
		top: calc(100% + 0.4rem);
		min-width: 10rem;
		margin: 0;
		padding: 0.3rem;
		list-style: none;
		background: var(--surface);
		border: 1px solid var(--border);
		border-radius: var(--radius);
		box-shadow: var(--shadow-lg);
	}

	li a,
	li button {
		display: block;
		width: 100%;
		padding: 0.5rem 0.7rem;
		border: 0;
		border-radius: 6px;
		background: transparent;
		color: var(--text);
		text-align: left;
		text-decoration: none;
		cursor: pointer;
	}

	li a:hover,
	li button:hover {
		background: var(--bg);
	}
</style>
