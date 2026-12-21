// Browser smoke test (`just web-e2e`): the real server binary, the real embedded web client, a real
// browser. Not part of `just test`. `e2e/global-setup.ts` starts the server and sets E2E_BASE_URL.
import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
	testDir: './e2e',
	globalSetup: './e2e/global-setup.ts',
	// One server, one session at a time: the steps of the smoke test build on each other.
	fullyParallel: false,
	workers: 1,
	retries: 0,
	timeout: 90_000,
	expect: { timeout: 10_000 },
	reporter: [['list']],
	projects: [
		{
			name: 'chromium',
			use: {
				...devices['Desktop Chrome'],
				// The tests look for the English text; the language follows the browser's.
				locale: 'en-US',
				// The audio test starts playback from a script-driven click; let Chromium play
				// without insisting on a "real" user gesture, and do not need an audio device.
				launchOptions: { args: ['--autoplay-policy=no-user-gesture-required'] }
			}
		}
	]
});
