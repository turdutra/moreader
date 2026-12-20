<script lang="ts">
	import { tick } from 'svelte';
	import type { FileInfo } from '../api/works';
	import { fileContentUrl } from '../api/works';
	import { basename, formatClock, sortTracks } from '../format';

	let { files, label }: { files: FileInfo[]; label: string } = $props();

	// Missing files cannot be played; the rest in track order.
	const tracks = $derived(sortTracks(files.filter((f) => !f.missing)));

	let current = $state(0);
	let audio: HTMLAudioElement | undefined = $state();
	let failure = $state<string | null>(null);

	const track = $derived(tracks[Math.min(current, tracks.length - 1)]);

	async function play(index: number) {
		current = index;
		failure = null;
		await tick(); // let the <audio> pick up the new src
		try {
			await audio?.play();
		} catch {
			// The browser blocked autoplay or the file cannot be decoded: the controls remain.
		}
	}

	function onEnded() {
		if (current + 1 < tracks.length) void play(current + 1);
	}
</script>

{#if tracks.length === 0}
	<p class="muted">No audio file is on disk right now.</p>
{:else}
	<div class="player">
		<audio
			bind:this={audio}
			controls
			preload="none"
			aria-label={label}
			src={fileContentUrl(track.id)}
			onended={onEnded}
			onerror={() => (failure = 'This track cannot be played.')}
		></audio>
		{#if failure}<p class="alert" role="alert">{failure}</p>{/if}

		{#if tracks.length > 1}
			<ol class="tracks" aria-label="Tracks">
				{#each tracks as t, i (t.id)}
					<li>
						<button
							class={{ active: i === current }}
							aria-current={i === current ? 'true' : undefined}
							onclick={() => play(i)}
						>
							<span class="n">{i + 1}</span>
							<span class="name">{basename(t.path)}</span>
							<span class="len">{formatClock(t.duration_s)}</span>
						</button>
					</li>
				{/each}
			</ol>
		{/if}
	</div>
{/if}

<style>
	.player {
		display: grid;
		gap: 0.6rem;
	}

	audio {
		width: 100%;
	}

	.tracks {
		list-style: none;
		margin: 0;
		padding: 0;
		max-height: 18rem;
		overflow-y: auto;
		border: 1px solid var(--border);
		border-radius: 8px;
	}

	li + li {
		border-top: 1px solid var(--border);
	}

	button {
		display: grid;
		grid-template-columns: 2rem 1fr auto;
		gap: 0.5rem;
		width: 100%;
		padding: 0.45rem 0.7rem;
		border: 0;
		background: transparent;
		color: var(--text);
		text-align: left;
		cursor: pointer;
	}

	button:hover {
		background: var(--bg);
	}

	button.active {
		background: var(--bg);
		font-weight: 600;
		box-shadow: inset 3px 0 var(--accent);
	}

	.n,
	.len {
		color: var(--muted);
		font-variant-numeric: tabular-nums;
	}

	.name {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>
