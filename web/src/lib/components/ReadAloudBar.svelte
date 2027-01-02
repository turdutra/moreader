<script lang="ts">
	// Read aloud with the browser's voices: play, pause, step, voice and speed. The bar exists
	// while it is open; closing it (or leaving the page) stops the speech.
	import { onMount, untrack } from 'svelte';
	import { safeStorage } from '../dictionary/language';
	import { t } from '../i18n/index.svelte';
	import {
		SPEECH_RATES,
		loadSpeechPrefs,
		pickVoice,
		saveSpeechPrefs,
		voicesFor
	} from '../speech/prefs';
	import { Speaker, type SpeechSource, type SpeechState } from '../speech/speaker';

	interface Props {
		source: SpeechSource;
		/** The book's language. */
		language: string | null;
		onclose: () => void;
		/** It began or stopped speaking (speaking counts as reading). */
		onspeaking?: (on: boolean) => void;
	}

	let { source, language, onclose, onspeaking }: Props = $props();

	let speech = $state<SpeechState>('idle');
	let failure = $state<string | null>(null);
	let prefs = $state(loadSpeechPrefs(safeStorage()));
	let voices = $state.raw<SpeechSynthesisVoice[]>([]);
	const offered = $derived(voicesFor(voices, language));
	const voice = $derived(pickVoice(voices, language, prefs.voice));

	const speaker = new Speaker<SpeechSynthesisUtterance>({
		synth: speechSynthesis,
		source: untrack(() => source),
		utterance: (text) => {
			const u = new SpeechSynthesisUtterance(text);
			const chosen = voice;
			if (chosen) u.voice = chosen;
			u.lang = chosen?.lang ?? language ?? '';
			u.rate = prefs.rate;
			return u;
		},
		onState: (state) => {
			speech = state;
			onspeaking?.(state === 'playing' || state === 'starting');
		},
		onError: (message) => (failure = message)
	});

	function play() {
		failure = null;
		if (speech === 'paused') speaker.resume();
		else void speaker.start();
	}

	/** The reader went somewhere else: go on from there, or forget the old place. */
	export function moved(): void {
		if (speaker.state === 'playing' || speaker.state === 'starting') void speaker.start();
		else speaker.stop();
	}

	function change(patch: Partial<typeof prefs>) {
		prefs = { ...prefs, ...patch };
		saveSpeechPrefs(safeStorage(), $state.snapshot(prefs));
		speaker.refresh();
	}

	onMount(() => {
		const load = () => (voices = speechSynthesis.getVoices());
		load();
		speechSynthesis.addEventListener?.('voiceschanged', load);
		const stop = () => speaker.stop();
		window.addEventListener('pagehide', stop);
		void speaker.start();
		return () => {
			speechSynthesis.removeEventListener?.('voiceschanged', load);
			window.removeEventListener('pagehide', stop);
			speaker.stop();
		};
	});
</script>

<div class="aloud" role="group" aria-label={t('reader.readAloud')} data-testid="read-aloud">
	<button
		type="button"
		class="btn small secondary"
		aria-label={t('reader.previousSentence')}
		onclick={() => speaker.skip(-1)}
	>
		⏮
	</button>
	{#if speech === 'playing' || speech === 'starting'}
		<button type="button" class="btn small" onclick={() => speaker.pause()}>
			{t('common.pause')}
		</button>
	{:else}
		<button type="button" class="btn small" onclick={play}>{t('common.play')}</button>
	{/if}
	<button
		type="button"
		class="btn small secondary"
		aria-label={t('reader.nextSentence')}
		onclick={() => speaker.skip(1)}
	>
		⏭
	</button>
	<button
		type="button"
		class="btn small secondary"
		onclick={() => {
			speaker.stop();
			onclose();
		}}
	>
		{t('reader.stop')}
	</button>
	<label>
		<span class="visually-hidden">{t('common.speed')}</span>
		<select value={prefs.rate} onchange={(e) => change({ rate: Number(e.currentTarget.value) })}>
			{#each SPEECH_RATES as rate (rate)}
				<option value={rate}>{rate}×</option>
			{/each}
		</select>
	</label>
	{#if offered.length > 0}
		<label class="voice">
			<span class="visually-hidden">{t('reader.voice')}</span>
			<select
				value={voice?.voiceURI ?? ''}
				onchange={(e) => change({ voice: e.currentTarget.value })}
			>
				{#each offered as v (v.voiceURI)}
					<option value={v.voiceURI}>{v.name} ({v.lang})</option>
				{/each}
			</select>
		</label>
	{/if}
	{#if failure}<span class="failure" role="alert">{failure}</span>{/if}
</div>

<style>
	.aloud {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		align-items: center;
		justify-content: center;
		padding: var(--space-2) var(--space-3);
		background: var(--surface);
		color: var(--text);
		border-top: 1px solid var(--border);
	}

	select {
		padding: 0.25rem 0.4rem;
		font-size: var(--text-sm);
	}

	.voice select {
		max-width: 14rem;
	}

	.failure {
		color: var(--danger);
		font-size: var(--text-sm);
	}
</style>
