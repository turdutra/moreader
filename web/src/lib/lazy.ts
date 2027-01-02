// Code that is loaded when it is needed: the readers and the dialogs that few visits open.
import { updated } from '$app/state';
import { t } from './i18n/index.svelte';

const RELOADED_KEY = 'moreader.reloadedAt';
/** A page that is still older than its files after this (a cache in between) is not loaded for ever. */
const AGAIN_MS = 60_000;

function mayReload(): boolean {
	try {
		const last = Number(sessionStorage.getItem(RELOADED_KEY) ?? 0);
		if (Date.now() - last < AGAIN_MS) return false;
		sessionStorage.setItem(RELOADED_KEY, String(Date.now()));
		return true;
	} catch {
		// Nothing can be remembered: better an error than a loop.
		return false;
	}
}

/**
 * Run a dynamic `import()`. After an update of the server the files of the page that is open are gone:
 * then the page is loaded again, with the new ones.
 */
export async function lazy<T>(load: () => Promise<T>): Promise<T> {
	try {
		return await load();
	} catch (e) {
		if ((await updated.check()) && mayReload()) {
			location.reload();
			return new Promise(() => {});
		}
		throw new Error(t('common.error.cannotReach'), { cause: e });
	}
}
