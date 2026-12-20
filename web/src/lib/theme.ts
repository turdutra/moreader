// The colour theme preference (system, light or dark) and how it reaches the page. Pure, except for
// the `storage` and `root` arguments the caller passes in, so it is tested without a browser.
//
// The preference lives in localStorage on this device. It is applied as `data-theme` on <html>;
// without the attribute the CSS follows `prefers-color-scheme` (styles/tokens.css). No inline
// script is involved (ADR 0009): `theme.svelte.ts` calls this from the root layout once the app
// script has loaded, so a person who chose dark on a light system can see the light background for
// a moment while the script downloads (see docs/brand/BRAND.md).

export type ThemePreference = 'system' | 'light' | 'dark';
export type ResolvedTheme = 'light' | 'dark';

export const THEME_PREFERENCES: readonly ThemePreference[] = ['system', 'light', 'dark'];
export const THEME_STORAGE_KEY = 'moreader.theme';

/** Any value (for example read from storage) as a valid preference; unknown means `system`. */
export function normalizePreference(raw: unknown): ThemePreference {
	return raw === 'light' || raw === 'dark' ? raw : 'system';
}

export function loadPreference(storage: Pick<Storage, 'getItem'> | null): ThemePreference {
	try {
		return normalizePreference(storage?.getItem(THEME_STORAGE_KEY));
	} catch {
		// storage blocked (private mode, cookies disabled): follow the system
		return 'system';
	}
}

/** `system` is the default, so it is stored as "nothing". */
export function savePreference(
	storage: Pick<Storage, 'setItem' | 'removeItem'> | null,
	preference: ThemePreference
): void {
	try {
		if (preference === 'system') storage?.removeItem(THEME_STORAGE_KEY);
		else storage?.setItem(THEME_STORAGE_KEY, preference);
	} catch {
		// the choice then lasts until the page is closed
	}
}

/** The theme in effect: the choice, or the system's when the choice is `system`. */
export function resolveTheme(preference: ThemePreference, systemDark: boolean): ResolvedTheme {
	if (preference === 'system') return systemDark ? 'dark' : 'light';
	return preference;
}

/** Put the preference on the root element: `data-theme` for light and dark, nothing for system. */
export function applyPreference(
	root: Pick<Element, 'setAttribute' | 'removeAttribute'>,
	preference: ThemePreference
): void {
	if (preference === 'system') root.removeAttribute('data-theme');
	else root.setAttribute('data-theme', preference);
}
