<script lang="ts">
	// "Hide 37 books from your library?" (ADR 0028).
	import { t } from '../../i18n/index.svelte';
	import Modal from '../Modal.svelte';

	interface Props {
		count: number;
		onconfirm: () => void;
		onclose: () => void;
	}

	let { count, onconfirm, onclose }: Props = $props();
</script>

<Modal title={t('common.hideManyTitle', { count })} {onclose}>
	<p>{t('common.hideManyBody')}</p>
	<div class="row">
		<button class="btn" type="button" onclick={onconfirm}>{t('common.hide')}</button>
		<button class="btn secondary" type="button" onclick={onclose}>{t('common.cancel')}</button>
	</div>
</Modal>

<style>
	p {
		margin: 0;
	}
</style>
