<script lang="ts">
	import AuthForm from '../../lib/components/AuthForm.svelte';
	import { loginErrorMessage } from '../../lib/format';
	import { t } from '../../lib/i18n/index.svelte';
	import { signIn } from '../../lib/session.svelte';

	async function submit(credentials: { username: string; password: string }) {
		// The layout then sends the user to `?next=` (or the library).
		await signIn(credentials);
	}
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('web.auth.loginTitle') })}</title>
</svelte:head>

<AuthForm
	title={t('web.auth.loginTitle')}
	submitLabel={t('web.auth.loginTitle')}
	onsubmit={submit}
	describe={loginErrorMessage}
/>
