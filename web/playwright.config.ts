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
	projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }]
});
