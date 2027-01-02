// The unit tests run in English whatever the machine's locale is: the language of the web client
// follows the browser's (i18n/README.md), and node's own `navigator` follows the system's.
Object.defineProperty(globalThis.navigator, 'languages', { value: ['en-US'], configurable: true });

// Both languages are there from the start, so that the tests need not wait for them.
const { languageReady, setLanguage } = await import('./lib/i18n/index.svelte');
await languageReady();
await setLanguage('pt-BR');
await setLanguage(null);

export {};
