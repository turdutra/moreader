<script lang="ts">
	import AuthForm from '../../lib/components/AuthForm.svelte';
	import { loginErrorMessage } from '../../lib/format';
	import { signIn } from '../../lib/session.svelte';

	async function submit(credentials: { username: string; password: string }) {
		// The layout then sends the user to `?next=` (or the library).
		await signIn(credentials);
	}
</script>

<svelte:head>
	<title>Log in · moreader</title>
</svelte:head>

<AuthForm title="Log in" submitLabel="Log in" onsubmit={submit} describe={loginErrorMessage} />
