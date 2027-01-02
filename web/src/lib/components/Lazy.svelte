<script lang="ts" generics="Props extends ComponentProps<Component>">
	// A component whose code is loaded when it is first shown.
	import { untrack, type Component, type ComponentProps } from 'svelte';
	import { errorMessage } from '../format';
	import { lazy } from '../lazy';

	interface LazyProps {
		load: () => Promise<{ default: Component<Props> }>;
		props: Props;
	}

	let { load, props }: LazyProps = $props();
	const code = lazy(untrack(() => load));
</script>

{#await code then { default: Shown }}
	<Shown {...props} />
{:catch error}
	<p class="alert" role="alert">{errorMessage(error)}</p>
{/await}
