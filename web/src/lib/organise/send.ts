// What to tell the reader when "Send to e-reader" fails (ADR 0014). Pure and tested.
import { ApiError } from '../api/client';
import { serverErrorText, t } from '../i18n/index.svelte';

/** "Wait 5 minutes" / "Wait 2 hours" for a `Retry-After` in seconds. */
export function waitText(seconds: number | null): string {
	if (seconds === null || seconds <= 0) return t('web.send.tryLater');
	const tryIn = (wait: string) => t('web.send.tryIn', { wait });
	if (seconds < 90)
		return tryIn(t('common.duration.seconds', { count: Math.max(1, Math.round(seconds)) }));
	const minutes = Math.round(seconds / 60);
	if (minutes < 90) return tryIn(t('common.duration.minutes', { count: minutes }));
	return tryIn(t('common.duration.hours', { count: Math.round(minutes / 60) }));
}

export function sendFailureMessage(error: ApiError): string {
	switch (error.status) {
		case 429:
			return t('web.send.tooMany', { wait: waitText(error.retryAfter) });
		case 413:
			return t('web.send.tooBig');
		case 400:
			return error.code === 'unsupported_format'
				? t('web.send.onlyFormats')
				: serverErrorText(error.code, error.message);
		case 404:
			return error.code === 'send_disabled'
				? t('web.send.cannotSendMail')
				: error.code === 'file_missing'
					? t('web.send.fileGone')
					: t('web.send.noLongerExists');
		case 0:
			return t('common.error.cannotReach');
		default:
			return serverErrorText(error.code, error.message) || t('web.send.failed');
	}
}
