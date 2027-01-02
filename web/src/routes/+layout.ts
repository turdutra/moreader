// Static SPA (ADR 0001): no server-side rendering, no prerendering; index.html is the fallback.
import { languageReady } from '../lib/i18n/index.svelte';

export const ssr = false;
export const prerender = false;

/** The texts of the page's language come beside the code of the page (hooks.client.ts asks for them). */
export const load = () => languageReady();
