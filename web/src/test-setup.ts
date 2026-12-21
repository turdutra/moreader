// The unit tests run in English whatever the machine's locale is: the language of the web client
// follows the browser's (i18n/README.md), and node's own `navigator` follows the system's.
Object.defineProperty(globalThis.navigator, 'languages', { value: ['en-US'], configurable: true });
