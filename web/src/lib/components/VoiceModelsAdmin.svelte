<script lang="ts">
	// The installed voice models of "Follow the voice…" (ADR 0040). They are installed from a book
	// that needs one; here they can be removed.
	import { onMount, untrack } from 'svelte';
	import { followsVoice, listVoiceModels, removeVoiceModel, type VoiceModel } from '../api/follow';
	import { errorMessage, formatBytes } from '../format';
	import { t } from '../i18n/index.svelte';
	import { session } from '../session.svelte';

	interface Props {
		/** What to show before the first load (tests). */
		initial?: VoiceModel[];
	}

	let { initial }: Props = $props();

	const POLL_MS = 3000;

	const supported = $derived(initial !== undefined || followsVoice(session.info));
	let models = $state.raw<VoiceModel[] | null>(untrack(() => initial ?? null));
	let error = $state<string | null>(null);
	let confirming = $state<string | null>(null);
	let working = $state(false);

	const shown = $derived((models ?? []).filter((m) => m.installed || m.installing));
	const installing = $derived(shown.some((m) => m.installing));

	async function load() {
		try {
			models = await listVoiceModels();
			error = null;
		} catch (e) {
			error = errorMessage(e);
		}
	}

	onMount(() => {
		if (followsVoice(session.info)) void load();
	});

	$effect(() => {
		if (!installing) return;
		const timer = setInterval(() => void load(), POLL_MS);
		return () => clearInterval(timer);
	});

	async function remove(language: string) {
		working = true;
		try {
			await removeVoiceModel(language);
			await load();
		} catch (e) {
			error = errorMessage(e);
		} finally {
			working = false;
			confirming = null;
		}
	}
</script>

{#if supported}
	<section class="card">
		<h2>{t('web.follow.models')}</h2>
		{#if error}<p class="alert" role="alert">{error}</p>{/if}
		{#if models && shown.length === 0}
			<p class="muted">{t('web.follow.noModels')}</p>
		{:else}
			<ul>
				{#each shown as model (model.language)}
					<li>
						<div class="what">
							<strong>{model.name}</strong>
							<span class="muted">
								{formatBytes(model.size)} ·
								<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- another site -->
								<a href={model.licence_url} target="_blank" rel="noopener noreferrer">
									{model.licence}
								</a>
							</span>
							{#if model.installing}
								<progress
									value={model.progress ?? undefined}
									max="1"
									aria-label={t('web.follow.installing')}
								></progress>
							{/if}
						</div>
						{#if confirming === model.language}
							<div class="row">
								<span>{t('web.follow.removeAsk', { name: model.name })}</span>
								<button
									class="btn small"
									disabled={working}
									onclick={() => void remove(model.language)}
								>
									{t('common.remove')}
								</button>
								<button class="btn secondary small" onclick={() => (confirming = null)}>
									{t('common.cancel')}
								</button>
							</div>
						{:else}
							<button class="btn secondary small" onclick={() => (confirming = model.language)}>
								{model.installing ? t('common.cancel') : t('common.remove')}
								<span class="visually-hidden">{model.name}</span>
							</button>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</section>
{/if}

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}

	li {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1.5rem;
		align-items: center;
		justify-content: space-between;
		padding: 0.5rem 0;
	}

	.what {
		display: grid;
		gap: 0.2rem;
	}

	.row {
		flex-wrap: wrap;
	}
</style>
