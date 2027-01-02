<script lang="ts" generics="Props extends ComponentProps<Component>">
	// A component whose code is loaded when it is first shown.
	import { untrack, type Component, type ComponentProps } from 'svelte';
	import { errorMessage } from '../format';
	import { t } from '../i18n/index.svelte';
	import { lazy } from '../lazy';

	interface LazyProps {
		load: () => Promise<{ default: Component<Props> }>;
		props: Props;
	}

	let { load, props }: LazyProps = $props();
	let code = $state.raw(lazy(untrack(() => load)));
</script>

{#await code then { default: Shown }}
	<Shown {...props} />
{:catch error}
	<p class="alert" role="alert">
		{errorMessage(error)}
		<button class="btn small" type="button" onclick={() => (code = lazy(load))}>
			{t('common.retry')}
		</button>
	</p>
{/await}
