<script lang="ts">
	// "You listened on, to about here" and "You read on, to about here" (ADR 0040): the offer of
	// the other format's place, in the reader and the player.
	import { t } from '../i18n/index.svelte';

	interface Props {
		/** Which format was used on. */
		other: 'listened' | 'read';
		/** The words of the place. */
		title: string;
		ongo: () => void;
		onstay: () => void;
	}

	let { other, title, ongo, onstay }: Props = $props();

	const text = $derived(
		title
			? t(other === 'listened' ? 'common.inStep.listened' : 'common.inStep.read', { title })
			: t(other === 'listened' ? 'common.inStep.listenedPlain' : 'common.inStep.readPlain')
	);
</script>

<div class="offer" data-testid="in-step-offer">
	<span role="status">{text}</span>
	<button class="btn small" type="button" onclick={ongo}>{t('reader.jumpThere')}</button>
	<button class="btn small secondary" type="button" onclick={onstay}>{t('reader.stayHere')}</button>
</div>

<style>
	.offer {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		align-items: center;
		justify-content: center;
		width: max-content;
		max-width: calc(100% - 1rem);
		margin: 0 auto;
		padding: 0.5rem 0.9rem;
		border: 1px solid var(--border);
		border-radius: 10px;
		background: var(--surface);
		color: var(--text);
		box-shadow: var(--shadow-lg);
		pointer-events: auto;
	}
</style>
