import { t } from './i18n/index.svelte';
import { ApiError } from './api/client';
import { errorMessage } from './format';

/** What went wrong with a read, in words (the one conflict the server has a code for). */
export function readError(error: unknown): string {
	return error instanceof ApiError && error.code === 'open_read_exists'
		? t('common.error.openReadExists')
		: errorMessage(error);
}
