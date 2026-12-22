<script lang="ts">
	// A button that opens a menu (the Read ▾, Download, Status and gear menus of the book page).
	// Arrow keys, Home and End move inside it, Escape closes it and gives the focus back. On a
	// narrow screen the menu is a sheet at the bottom, so it never leaves the screen.
	import { untrack, type Snippet } from 'svelte';
	import type { MenuItem, MenuSection } from '../bookPage';

	interface Props {
		/** The accessible name of the button (its visible text, when it has one). */
		label: string;
		sections: MenuSection[];
		onselect?: (id: string) => void;
		/** What the button shows instead of the label (an icon; the label is then its name). */
		icon?: Snippet;
		buttonClass?: string;
		disabled?: boolean;
		/** Line the menu up with the button's right edge (a button at the right of a bar). */
		end?: boolean;
		/** Open above the button (the player at the bottom of the screen). */
		up?: boolean;
		/** Open at first (tests). */
		initialOpen?: boolean;
	}

	let {
		label,
		sections,
		onselect,
		icon,
		buttonClass = 'btn secondary',
		disabled = false,
		end = false,
		up = false,
		initialOpen = false
	}: Props = $props();

	let open = $state(untrack(() => initialOpen));
	let root: HTMLElement | undefined = $state();
	let trigger: HTMLButtonElement | undefined = $state();
	let list: HTMLElement | undefined = $state();

	const entries = () =>
		Array.from(list?.querySelectorAll<HTMLElement>('[role^="menuitem"]:not([disabled])') ?? []);

	function close(refocus = false) {
		open = false;
		if (refocus) trigger?.focus();
	}

	function toggle() {
		open = !open;
		if (open) queueMicrotask(() => entries()[0]?.focus());
	}

	function onWindowClick(event: MouseEvent) {
		if (open && root && !root.contains(event.target as Node)) close();
	}

	function onkeydown(event: KeyboardEvent) {
		if (!open) return;
		if (event.key === 'Escape') {
			event.preventDefault();
			event.stopPropagation();
			close(true);
			return;
		}
		if (event.key === 'Tab') {
			close();
			return;
		}
		if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
		event.preventDefault();
		const items = entries();
		const at = items.indexOf(document.activeElement as HTMLElement);
		let next: number;
		if (event.key === 'ArrowDown') next = (at + 1) % items.length;
		else if (event.key === 'ArrowUp') next = (at <= 0 ? items.length : at) - 1;
		else next = event.key === 'Home' ? 0 : items.length - 1;
		items[next]?.focus();
	}

	function choose(item: MenuItem) {
		close(!item.href);
		onselect?.(item.id);
	}
</script>

<svelte:window onclick={onWindowClick} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="dropdown" bind:this={root} {onkeydown}>
	<button
		bind:this={trigger}
		class={buttonClass}
		type="button"
		aria-haspopup="menu"
		aria-expanded={open}
		aria-label={icon ? label : undefined}
		title={icon ? label : undefined}
		{disabled}
		onclick={toggle}
	>
		{#if icon}{@render icon()}{:else}{label} <span aria-hidden="true">▾</span>{/if}
	</button>
	{#if open}
		<div class={['sheet', { end, up }]} role="menu" aria-label={label} bind:this={list}>
			{#each sections as section, i (section.id)}
				{#if i > 0}<div class="divider" role="separator"></div>{/if}
				<div role="group" aria-label={section.label}>
					{#if section.label}<div class="heading" aria-hidden="true">{section.label}</div>{/if}
					{#each section.items as item (item.id)}
						{#if item.href}
							<!-- eslint-disable svelte/no-navigation-without-resolve -- made by the caller, with resolve() or an API file -->
							<a
								class="entry"
								role="menuitem"
								tabindex="-1"
								href={item.href}
								download={item.download ? '' : undefined}
								data-sveltekit-reload={item.download ? '' : undefined}
								onclick={() => choose(item)}
							>
								<span class="name">{item.label}</span>
								{#if item.detail}<span class="detail">{item.detail}</span>{/if}
							</a>
							<!-- eslint-enable svelte/no-navigation-without-resolve -->
						{:else}
							<button
								class="entry"
								type="button"
								role={item.checked === undefined
									? 'menuitem'
									: item.toggle
										? 'menuitemcheckbox'
										: 'menuitemradio'}
								aria-checked={item.checked}
								tabindex="-1"
								disabled={item.disabled}
								onclick={() => choose(item)}
							>
								<span class="name">
									{#if item.checked !== undefined}
										<span class="tick" aria-hidden="true">{item.checked ? '✓' : ''}</span>
									{/if}{item.label}
								</span>
								{#if item.spoken}<span class="visually-hidden">, {item.spoken}</span>{/if}
								{#if item.detail}
									<span class="detail" aria-hidden={item.spoken ? 'true' : undefined}>
										{item.detail}
									</span>
								{/if}
							</button>
						{/if}
					{/each}
				</div>
			{/each}
		</div>
	{/if}
</div>

<style>
	.dropdown {
		position: relative;
		display: inline-flex;
	}

	.sheet {
		position: absolute;
		z-index: 8;
		top: calc(100% + 0.3rem);
		left: 0;
		min-width: 13rem;
		max-width: min(24rem, calc(100vw - 2rem));
		max-height: 60vh;
		overflow-y: auto;
		padding: var(--space-1);
		background: var(--surface-raised);
		border: 1px solid var(--border-strong);
		border-radius: var(--radius);
		box-shadow: var(--shadow-lg);
	}

	.sheet.end {
		left: auto;
		right: 0;
	}

	.sheet.up {
		top: auto;
		bottom: calc(100% + 0.3rem);
	}

	@media (max-width: 36rem) {
		.sheet,
		.sheet.end,
		.sheet.up {
			position: fixed;
			top: auto;
			right: 1rem;
			left: 1rem;
			bottom: calc(1rem + var(--miniplayer-h, 0px));
			max-width: none;
		}
	}

	.entry {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: var(--space-4);
		width: 100%;
		padding: 0.5rem 0.7rem;
		border: 0;
		border-radius: var(--radius-sm);
		background: transparent;
		color: var(--text);
		text-align: left;
		text-decoration: none;
		cursor: pointer;
	}

	.entry:hover:not(:disabled),
	.entry:focus-visible {
		background: var(--accent-soft);
		color: var(--text);
	}

	.entry:disabled {
		color: var(--muted);
		cursor: default;
	}

	.name {
		overflow-wrap: anywhere;
	}

	.detail {
		flex: none;
		max-width: 50%;
		color: var(--muted);
		font-size: var(--text-sm);
		font-variant-numeric: tabular-nums;
		overflow-wrap: anywhere;
	}

	.tick {
		display: inline-block;
		width: 1.2rem;
	}

	.divider {
		margin: var(--space-1) 0;
		border-top: 1px solid var(--border);
	}

	.heading {
		padding: 0.25rem 0.7rem;
		color: var(--muted);
		font-size: var(--text-xs);
		font-weight: var(--weight-bold);
		text-transform: uppercase;
	}
</style>
