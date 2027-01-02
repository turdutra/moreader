<script lang="ts">
	// "Follow the voice…" (ADR 0040, level 2): the admin prepares a book so that the reader can mark
	// the sentence being spoken. Asks again every few seconds only while something runs.
	import { onMount, untrack } from 'svelte';
	import {
		acceptAlignment,
		getAlignment,
		installVoiceModel,
		listVoiceModels,
		removeAlignment,
		removeVoiceModel,
		startAlignment,
		type Alignment,
		type VoiceModel
	} from '../api/follow';
	import { dialogState, percent } from '../follow/admin';
	import { errorMessage, formatBytes } from '../format';
	import { t } from '../i18n/index.svelte';
	import Modal from './Modal.svelte';

	interface Props {
		workId: number;
		onclose: () => void;
		/** What to show before the first load (tests). */
		initial?: { alignment: Alignment; models: VoiceModel[] };
	}

	let { workId, onclose, initial }: Props = $props();

	const POLL_MS = 3000;

	let alignment = $state.raw<Alignment | null>(untrack(() => initial?.alignment ?? null));
	let models = $state.raw<VoiceModel[]>(untrack(() => initial?.models ?? []));
	let loadError = $state<string | null>(null);
	let actionError = $state<string | null>(null);
	let working = $state(false);
	let inflight: Promise<void> | null = null;

	const view = $derived(alignment && dialogState(alignment, models));
	/** The language of the model that is missing. */
	const needed = $derived(view?.missing?.language ?? '');
	const model = $derived(models.find((m) => m.language === alignment?.language) ?? null);

	async function refresh() {
		try {
			[alignment, models] = await Promise.all([getAlignment(workId), listVoiceModels()]);
			loadError = null;
		} catch (e) {
			loadError = errorMessage(e);
		}
	}

	function load(): Promise<void> {
		inflight ??= refresh().finally(() => (inflight = null));
		return inflight;
	}

	onMount(load);

	$effect(() => {
		if (!view?.busy) return;
		const timer = setInterval(() => void load(), POLL_MS);
		return () => clearInterval(timer);
	});

	async function act(action: () => Promise<unknown>) {
		if (working) return;
		working = true;
		actionError = null;
		try {
			await action();
		} catch (e) {
			actionError = errorMessage(e);
		}
		try {
			// One asked before the action would show the old state.
			await inflight;
			await load();
		} finally {
			working = false;
		}
	}
</script>

<Modal title={t('web.follow.title')} {onclose}>
	<p class="muted">{t('web.follow.intro')}</p>

	{#if loadError}<p class="alert" role="alert">{loadError}</p>{/if}
	{#if actionError}<p class="alert" role="alert">{actionError}</p>{/if}

	{#if !alignment || !view}
		{#if !loadError}<p role="status">{t('common.loading')}</p>{/if}
	{:else}
		{#if view.missing}
			<div class="model">
				<p>
					{t('web.follow.needsModel', {
						name: view.missing.name,
						size: formatBytes(view.missing.size)
					})}
				</p>
				<p class="muted small">
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- another site -->
					<a href={view.missing.licence_url} target="_blank" rel="noopener noreferrer">
						{t('web.follow.licence', { licence: view.missing.licence })}
					</a>
					·
					<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- another site -->
					<a href={view.missing.source_url} target="_blank" rel="noopener noreferrer">
						{t('web.follow.source')}
					</a>
				</p>
				{#if view.missing.error}<p class="alert" role="alert">{view.missing.error}</p>{/if}
				{#if view.missing.installing}
					<p role="status">{t('web.follow.installing')}</p>
					<progress value={view.missing.progress ?? undefined} max="1"></progress>
				{/if}
			</div>
		{/if}

		{#if alignment.state === 'queued' || alignment.state === 'running'}
			<p role="status">
				{alignment.state === 'queued' ? t('web.follow.queued') : t('web.follow.running')}
			</p>
			<progress value={alignment.progress ?? undefined} max="1" aria-label={t('web.follow.title')}
			></progress>
		{:else if alignment.state === 'done'}
			<p role="status">{t('web.follow.done', { percent: percent(alignment.matched) })}</p>
		{:else if alignment.state === 'doubtful'}
			<p role="status">{t('web.follow.doubtful', { percent: percent(alignment.matched) })}</p>
		{:else if alignment.state === 'failed'}
			<p class="alert" role="alert">{alignment.error ?? t('web.follow.failed')}</p>
		{/if}

		<div class="row">
			{#if view.missing}
				{#if view.missing.installing}
					<button
						class="btn secondary"
						disabled={working}
						onclick={() => act(() => removeVoiceModel(needed))}
					>
						{t('common.cancel')}
					</button>
				{:else}
					<button
						class="btn"
						disabled={working}
						onclick={() => act(() => installVoiceModel(needed))}
					>
						{t('web.follow.install')}
					</button>
				{/if}
			{/if}
			{#if !view.missing && !model && !alignment.model_installed}
				<p class="muted">{t('web.follow.noModel')}</p>
			{/if}
			{#if view.canStart}
				<button class="btn" disabled={working} onclick={() => act(() => startAlignment(workId))}>
					{alignment.state === 'failed' ? t('web.follow.startAgain') : t('web.follow.start')}
				</button>
			{/if}
			{#if view.canAccept}
				<button class="btn" disabled={working} onclick={() => act(() => acceptAlignment(workId))}>
					{t('web.follow.accept')}
				</button>
			{/if}
			{#if view.canStop}
				<button
					class="btn secondary"
					disabled={working}
					onclick={() => act(() => removeAlignment(workId))}
				>
					{t('web.follow.stop')}
				</button>
			{/if}
			{#if view.canRemove}
				<button
					class="btn secondary"
					disabled={working}
					onclick={() => act(() => removeAlignment(workId))}
				>
					{t('common.remove')}
				</button>
			{/if}
		</div>
	{/if}
</Modal>

<style>
	progress {
		width: 100%;
		accent-color: var(--accent);
	}

	.row {
		flex-wrap: wrap;
	}

	.small {
		font-size: 0.85rem;
	}

	.model p {
		margin: 0 0 0.4rem;
	}
</style>
