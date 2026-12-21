<script lang="ts">
	import AuthForm from '../../lib/components/AuthForm.svelte';
	import { errorMessage } from '../../lib/format';
	import { t } from '../../lib/i18n/index.svelte';
	import type { Credentials } from '../../lib/api/auth';
	import { signUp } from '../../lib/session.svelte';

	async function submit(credentials: Credentials, setupCode: string) {
		// The layout then sends the new admin to the library.
		await signUp({ ...credentials, setup_code: setupCode });
	}
</script>

<svelte:head>
	<title>{t('web.pageTitle.suffix', { page: t('web.auth.setupTitle') })}</title>
</svelte:head>

<AuthForm
	title={t('web.auth.welcome')}
	intro={t('web.auth.welcomeIntro')}
	submitLabel={t('web.auth.createAccount')}
	newPassword
	setupCode
	onsubmit={submit}
	describe={errorMessage}
/>
