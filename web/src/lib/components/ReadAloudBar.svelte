<script lang="ts">
	// Read aloud with the browser's voices, or those of the server's speech server (ADR 0039):
	// play, pause, step, voice and speed. The bar exists while it is open; closing it (or leaving
	// the page) stops the speech.
	import { onMount, untrack } from 'svelte';
	import { speechClip, speechEnabled, speechVoices, type ServerVoiceInfo } from '../api/speech';
	import { safeStorage } from '../dictionary/language';
	import { t } from '../i18n/index.svelte';
	import { pause as pauseAudiobook, reclaimMediaSession } from '../player/player.svelte';
	import { session } from '../session.svelte';
	import {
		SPEECH_RATES,
		loadSpeechPrefs,
		pickVoice,
		savedVoice,
		saveSpeechPrefs,
		serverChoice,
		serverVoiceId,
		serverVoicesFor,
		voicesFor,
		withVoice
	} from '../speech/prefs';
	import { MAX_UTTERANCE } from '../speech/sentences';
	import {
		ServerUtterance,
		ServerVoice,
		speechAudio,
		unlockSpeechAudio
	} from '../speech/serverVoice';
	import { Speaker, type SpeechSource, type SpeechState } from '../speech/speaker';

	interface Props {
		source: SpeechSource;
		/** The book's language. */
		language: string | null;
		/** For the system's media controls. */
		title?: string;
		onclose: () => void;
		/** It began or stopped speaking (speaking counts as reading). */
		onspeaking?: (on: boolean) => void;
	}

	let { source, language, title = '', onclose, onspeaking }: Props = $props();

	let speech = $state<SpeechState>('idle');
	let failure = $state<string | null>(null);
	let prefs = $state(loadSpeechPrefs(safeStorage()));
	let voices = $state.raw<SpeechSynthesisVoice[]>([]);
	const offered = $derived(voicesFor(voices, language));
	const chosen = $derived(savedVoice(prefs, language));
	const voice = $derived(pickVoice(voices, language, chosen));

	const hasSynthesis = typeof speechSynthesis !== 'undefined';
	let serverVoices = $state.raw<ServerVoiceInfo[]>([]);
	const offeredServer = $derived(serverVoicesFor(serverVoices, language));
	/** The server's voice failed: the browser's goes on until a voice is chosen again. */
	let serverDown = $state(false);
	let notice = $state<string | null>(null);
	const serverVoice = $derived(
		serverDown ? null : (offeredServer.find((v) => v.id === serverVoiceId(chosen)) ?? null)
	);
	const server = speechEnabled(session.info) ? new ServerVoice(speechClip, speechAudio()) : null;

	/** Say once that the server's voice is not there; the browser's takes over. */
	function fellBack(): boolean {
		if (!hasSynthesis) return false;
		serverDown = true;
		server?.close();
		notice = t('reader.voiceFellBack');
		return true;
	}

	type Said = SpeechSynthesisUtterance | ServerUtterance;

	const speaker = new Speaker<Said>({
		synth: {
			speak: (u, upcoming) => {
				if (u instanceof ServerUtterance) server?.speak(u, upcoming);
				else if (hasSynthesis) speechSynthesis.speak(u);
			},
			cancel: () => {
				if (hasSynthesis) speechSynthesis.cancel();
				server?.cancel();
			}
		},
		source: untrack(() => source),
		utterance: (text) => {
			if (serverVoice) {
				const lang = language ?? serverVoice.language;
				return new ServerUtterance(text, serverVoice.id, lang, prefs.rate);
			}
			const u = new SpeechSynthesisUtterance(text);
			if (voice) u.voice = voice;
			u.lang = voice?.lang ?? language ?? '';
			u.rate = prefs.rate;
			return u;
		},
		maxLength: () => (serverVoice ? 1000 : MAX_UTTERANCE),
		fallback: () => serverVoice !== null && fellBack(),
		onState: (state) => {
			speech = state;
			onspeaking?.(state === 'playing' || state === 'starting');
		},
		onError: (message) => (failure = message)
	});

	// The lock screen and headset buttons, while the audio element is what plays.
	const media = typeof navigator !== 'undefined' && 'mediaSession' in navigator;
	const ACTIONS = ['play', 'pause', 'previoustrack', 'nexttrack', 'stop'] as const;
	let holdsMedia = false;

	function releaseMedia() {
		if (!holdsMedia) return;
		holdsMedia = false;
		for (const action of ACTIONS) navigator.mediaSession.setActionHandler(action, null);
		navigator.mediaSession.metadata = null;
		navigator.mediaSession.playbackState = 'none';
		reclaimMediaSession();
	}

	$effect(() => {
		if (!media || !serverVoice || speech === 'idle') return releaseMedia();
		if (!holdsMedia) {
			holdsMedia = true;
			navigator.mediaSession.metadata = new MediaMetadata({
				title,
				artist: t('reader.readAloud')
			});
			const handlers = {
				play,
				pause: () => speaker.pause(),
				previoustrack: () => speaker.skip(-1),
				nexttrack: () => speaker.skip(1),
				stop: () => speaker.pause()
			};
			for (const action of ACTIONS) {
				navigator.mediaSession.setActionHandler(action, handlers[action]);
			}
		}
		navigator.mediaSession.playbackState = speech === 'paused' ? 'paused' : 'playing';
	});

	function play() {
		failure = null;
		pauseAudiobook();
		if (server) unlockSpeechAudio();
		if (speech === 'paused') speaker.resume();
		else void speaker.start();
	}

	/** The reader went somewhere else: go on from there, or forget the old place. */
	export function moved(): void {
		if (speaker.state === 'playing' || speaker.state === 'starting') void speaker.start();
		else speaker.stop();
	}

	function change(patch: Partial<typeof prefs>) {
		if (patch.voices) {
			serverDown = false;
			notice = null;
		}
		prefs = { ...prefs, ...patch };
		saveSpeechPrefs(safeStorage(), $state.snapshot(prefs));
		speaker.refresh();
	}

	onMount(() => {
		const load = () => (voices = hasSynthesis ? speechSynthesis.getVoices() : []);
		load();
		if (hasSynthesis) speechSynthesis.addEventListener?.('voiceschanged', load);
		const stop = () => speaker.stop();
		window.addEventListener('pagehide', stop);
		pauseAudiobook();
		let open = true;
		const listed = server
			? speechVoices().then(
					(list) => void (serverVoices = list),
					() => void (serverVoiceId(chosen) !== null && fellBack())
				)
			: null;
		// Only a server voice has to wait for the list: the browser speaks best straight after a tap.
		if (listed && serverVoiceId(chosen) !== null) {
			void listed.then(() => open && speaker.start());
		} else void speaker.start();
		return () => {
			open = false;
			if (hasSynthesis) speechSynthesis.removeEventListener?.('voiceschanged', load);
			window.removeEventListener('pagehide', stop);
			speaker.stop();
			server?.close();
			releaseMedia();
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
	{#if offered.length > 0 || offeredServer.length > 0}
		<label class="voice">
			<span class="visually-hidden">{t('reader.voice')}</span>
			<select
				value={serverVoice ? serverChoice(serverVoice.id) : (voice?.voiceURI ?? '')}
				onchange={(e) => change(withVoice(prefs, language, e.currentTarget.value))}
			>
				{#if offeredServer.length > 0}
					<optgroup label={t('reader.serverVoices')}>
						{#each offeredServer as v (v.id)}
							<option value={serverChoice(v.id)}>
								{v.language ? `${v.name} (${v.language})` : v.name}
							</option>
						{/each}
					</optgroup>
				{/if}
				{#if offered.length > 0}
					<optgroup label={t('reader.browserVoices')}>
						{#each offered as v (v.voiceURI)}
							<option value={v.voiceURI}>{v.name} ({v.lang})</option>
						{/each}
					</optgroup>
				{/if}
			</select>
		</label>
	{/if}
	{#if failure}<span class="failure" role="alert">{failure}</span>{/if}
	{#if notice}<span class="notice" role="status">{notice}</span>{/if}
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

	.failure,
	.notice {
		font-size: var(--text-sm);
	}

	.failure {
		color: var(--danger);
	}
</style>
