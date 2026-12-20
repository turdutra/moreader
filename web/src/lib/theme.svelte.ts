// The theme state of the running app: the user's preference, the system's, and what is in effect.
// `initTheme()` is called once by the root layout. The pure parts are in `theme.ts`.
import {
	applyPreference,
	loadPreference,
	resolveTheme,
	savePreference,
	THEME_STORAGE_KEY,
	type ResolvedTheme,
	type ThemePreference
} from './theme';

export const theme = $state<{ preference: ThemePreference; systemDark: boolean }>({
	preference: 'system',
	systemDark: false
});

/** The theme in effect right now ('light' or 'dark'). */
export function resolvedTheme(): ResolvedTheme {
	return resolveTheme(theme.preference, theme.systemDark);
}

function storage(): Storage | null {
	try {
		return typeof localStorage === 'undefined' ? null : localStorage;
	} catch {
		return null;
	}
}

let started = false;

/** Read the saved choice, apply it, and follow the system setting and other tabs. Idempotent. */
export function initTheme(): void {
	if (started || typeof document === 'undefined') return;
	started = true;
	theme.preference = loadPreference(storage());
	applyPreference(document.documentElement, theme.preference);

	const query = window.matchMedia('(prefers-color-scheme: dark)');
	theme.systemDark = query.matches;
	query.addEventListener('change', (e) => (theme.systemDark = e.matches));

	// Another tab changed the choice.
	window.addEventListener('storage', (e) => {
		if (e.key !== THEME_STORAGE_KEY && e.key !== null) return;
		theme.preference = loadPreference(storage());
		applyPreference(document.documentElement, theme.preference);
	});
}

export function setThemePreference(preference: ThemePreference): void {
	theme.preference = preference;
	savePreference(storage(), preference);
	if (typeof document !== 'undefined') applyPreference(document.documentElement, preference);
}
