<script lang="ts">
	import AuthForm from '../../lib/components/AuthForm.svelte';
	import { errorMessage } from '../../lib/format';
	import type { Credentials } from '../../lib/api/auth';
	import { signUp } from '../../lib/session.svelte';

	async function submit(credentials: Credentials, setupCode: string) {
		// The layout then sends the new admin to the library.
		await signUp({ ...credentials, setup_code: setupCode });
	}
</script>

<svelte:head>
	<title>Set up · moreader</title>
</svelte:head>

<AuthForm
	title="Welcome to moreader"
	intro="Create the first account. It becomes the administrator."
	submitLabel="Create account"
	newPassword
	setupCode
	onsubmit={submit}
	describe={errorMessage}
/>
