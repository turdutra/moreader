// Code that is loaded when it is needed: the readers and the dialogs that few visits open.
import { updated } from '$app/state';
import { t } from './i18n/index.svelte';

/**
 * Run a dynamic `import()`. After an update of the server the files of the page that is open are gone:
 * then the page is loaded again, with the new ones.
 */
export async function lazy<T>(load: () => Promise<T>): Promise<T> {
	try {
		return await load();
	} catch (e) {
		if (await updated.check()) {
			location.reload();
			return new Promise(() => {});
		}
		throw new Error(t('common.error.cannotReach'), { cause: e });
	}
}
