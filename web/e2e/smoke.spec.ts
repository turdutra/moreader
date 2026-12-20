// Browser smoke test of the whole stack: log in, browse, search, open an audiobook and fetch its
// audio with a Range request, visit settings and admin, log out. It also fails on any console
// error (which is where Chromium reports Content-Security-Policy violations) or uncaught exception.
import { expect, test, type ConsoleMessage, type Page } from '@playwright/test';

const baseURL = process.env.E2E_BASE_URL;
const user = process.env.E2E_ADMIN_USER ?? 'admin';
const password = process.env.E2E_ADMIN_PASSWORD ?? '';

test.use({ baseURL });

/** Console errors and page exceptions seen so far. */
function watchErrors(page: Page): string[] {
	const problems: string[] = [];
	page.on('console', (message: ConsoleMessage) => {
		if (message.type() !== 'error') return;
		const url = message.location().url;
		// Not signed in yet: the app asks /auth/me and gets 401, which Chromium logs. Expected.
		if (/status of 401/.test(message.text()) && url.endsWith('/api/v1/auth/me')) return;
		problems.push(`console.error: ${message.text()} (${url})`);
	});
	page.on('pageerror', (error) => problems.push(`uncaught: ${error.message}`));
	// A CSP violation is also an event on the page; collect it in case it is not logged.
	void page.addInitScript(() => {
		document.addEventListener('securitypolicyviolation', (event) => {
			console.error(
				`CSP violation: ${event.violatedDirective} blocked ${event.blockedURI || 'inline'}`
			);
		});
	});
	return problems;
}

async function logIn(page: Page) {
	await page.goto('/');
	await expect(page).toHaveURL(/\/login/);
	await page.getByLabel('Username').fill(user);
	await page.getByLabel('Password').fill(password);
	await page.getByRole('button', { name: 'Log in' }).click();
	await expect(page.getByRole('heading', { name: 'Library', level: 1 })).toBeAttached();
}

test('log in, browse, search, play, settings, admin, log out', async ({ page }) => {
	const problems = watchErrors(page);

	// --- Log in -------------------------------------------------------------------------------
	await logIn(page);
	await expect(page).toHaveURL(/\/$/);

	// --- The library grid: five books, each with a cover ---------------------------------------
	const covers = page.getByTestId('cover');
	await expect(covers).toHaveCount(5);
	await expect(page.getByRole('status').filter({ hasText: /\d+\s+books?/ })).toHaveText(
		/5\s+books/
	);
	// The thumbnails are real images that the browser could decode.
	await expect
		.poll(() =>
			page.$$eval(
				'[data-testid=cover] img',
				(images) =>
					images.length > 0 && images.every((i) => (i as HTMLImageElement).naturalWidth > 0)
			)
		)
		.toBe(true);
	// One library: no library filter yet.
	await expect(page.getByLabel('Library', { exact: true })).toHaveCount(0);

	// --- Search narrows the grid ---------------------------------------------------------------
	await page.getByRole('searchbox').fill('raven');
	await expect(page).toHaveURL(/[?&]q=raven/);
	await expect(covers.first()).toBeVisible();
	await expect.poll(() => covers.count()).toBeLessThan(5);
	await expect.poll(() => covers.count()).toBeGreaterThan(0);
	await page.getByRole('searchbox').fill('');
	await expect(page).not.toHaveURL(/q=/);
	await expect(covers).toHaveCount(5);

	// --- The library filter appears with a second library --------------------------------------
	const extra = process.env.E2E_EXTRA_LIBRARY ?? '';
	const created = await page.request.post('/api/v1/libraries', {
		headers: { 'X-Requested-With': 'moreader' },
		data: { name: 'Second', root: extra }
	});
	expect(created.status(), await created.text()).toBe(201);
	await page.reload();
	const filter = page.getByLabel('Library', { exact: true });
	await expect(filter).toBeVisible();
	await expect(filter.locator('option')).toHaveText(['All libraries', 'Books (5)', 'Second (0)']);
	await filter.selectOption({ label: 'Second (0)' });
	await expect(page).toHaveURL(/[?&]library=\d+/);
	await expect(page.getByTestId('empty')).toBeVisible();
	await filter.selectOption({ label: 'Books (5)' });
	await expect(covers).toHaveCount(5);
	await filter.selectOption({ label: 'All libraries' });
	await expect(page).not.toHaveURL(/library=/);

	// --- A work page: the MP3 audiobook plays --------------------------------------------------
	await page.goto('/?kind=audio');
	await expect(covers.first()).toBeVisible();
	const audioWorks = await covers.count();
	expect(audioWorks).toBeGreaterThan(0);
	// The audiobook that is split into MP3 tracks (the player lists its tracks).
	let found = false;
	for (let i = 0; i < audioWorks && !found; i += 1) {
		await page.goto('/?kind=audio');
		await expect(covers.first()).toBeVisible();
		await page.locator('ul.grid a.book').nth(i).click();
		await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
		await expect(page.locator('audio')).toBeAttached();
		found = (await page.getByRole('list', { name: 'Tracks' }).count()) > 0;
	}
	expect(found, 'an audiobook with several MP3 tracks').toBe(true);
	const src = await page.locator('audio').getAttribute('src');
	expect(src).toMatch(/^\/api\/v1\/files\/\d+\/content$/);
	const ranged = await page.evaluate(async (url) => {
		const response = await fetch(url, { headers: { Range: 'bytes=0-1023' } });
		const body = await response.arrayBuffer();
		return {
			status: response.status,
			type: response.headers.get('content-type'),
			range: response.headers.get('content-range'),
			length: body.byteLength
		};
	}, src!);
	expect(ranged.status).toBe(206);
	expect(ranged.type).toBe('audio/mpeg');
	expect(ranged.range).toMatch(/^bytes 0-1023\//);
	expect(ranged.length).toBe(1024);
	// The browser itself can load the audio metadata.
	await expect
		.poll(() =>
			page.locator('audio').evaluate(async (el: HTMLAudioElement) => {
				el.preload = 'metadata';
				el.load();
				for (let i = 0; i < 50 && el.readyState < 1 && !el.error; i += 1) {
					await new Promise((done) => setTimeout(done, 100));
				}
				return el.error ? `error ${el.error.code}` : el.readyState >= 1 ? 'ok' : 'timeout';
			})
		)
		.toBe('ok');

	// --- Settings and admin --------------------------------------------------------------------
	await page.goto('/settings');
	await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
	await expect(page.getByRole('heading', { name: 'My devices' })).toBeVisible();
	await page.goto('/admin');
	await expect(page.getByRole('heading', { name: 'Admin', level: 1 })).toBeVisible();
	await expect(page.getByRole('heading', { name: 'Libraries' })).toBeVisible();
	await expect(page.getByTestId('scan-state').first()).toHaveText(/idle/);

	// --- Log out -------------------------------------------------------------------------------
	await page.goto('/');
	await page.getByRole('button', { name: new RegExp(user, 'i') }).click();
	await page.getByRole('menuitem', { name: 'Log out' }).click();
	await expect(page).toHaveURL(/\/login/);
	// The session is really gone: the API says 401 now.
	const me = await page.request.get('/api/v1/auth/me');
	expect(me.status()).toBe(401);

	expect(problems, problems.join('\n')).toEqual([]);
});
