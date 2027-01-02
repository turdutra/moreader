// What must not go wrong when something does (ADR 0009, 0033): hostile books, a server that is away, two
// people with one browser, two devices with one book. Runs after the others (by name), on its own sessions.
import {
	expect,
	test,
	type APIRequestContext,
	type Browser,
	type BrowserContext,
	type Page
} from '@playwright/test';
import { notesEpub } from './global-setup';
import { HOSTILE_TYPES, hostileEpub, hostileMobi } from './hostile';

const baseURL = process.env.E2E_BASE_URL;
const headers = { 'X-Requested-With': 'moreader' };
const admin = {
	username: process.env.E2E_ADMIN_USER ?? 'admin',
	password: process.env.E2E_ADMIN_PASSWORD ?? ''
};
const other = { username: 'the-other', password: 'e2e-other-horse-battery' };

const now = () => Math.floor(Date.now() / 1000);

async function signIn(context: BrowserContext, who = admin): Promise<void> {
	const login = await context.request.post('/api/v1/auth/login', { headers, data: who });
	expect(login.status(), await login.text()).toBe(200);
	// Not the page a new account sees first, and in English again.
	const done = { headers, data: { setup_done: true, ui_language: 'en' } };
	expect((await context.request.patch('/api/v1/me/settings', done)).ok()).toBe(true);
}

/** A browser of somebody who is signed in. */
async function browserOf(browser: Browser, who = admin): Promise<BrowserContext> {
	const context = await browser.newContext({ baseURL, locale: 'en-US' });
	await signIn(context, who);
	return context;
}

interface Found {
	work: number;
	item: number;
}

/** By the name of its file: the tests before these give some books another title and author. */
async function find(api: APIRequestContext, file: RegExp, kind: string): Promise<Found> {
	const list = await (await api.get('/api/v1/works?limit=100')).json();
	for (const { id: work } of list.items as { id: number }[]) {
		const detail = await (await api.get(`/api/v1/works/${work}`)).json();
		for (const item of detail.items as { id: number; kind: string }[]) {
			if (item.kind !== kind) continue;
			const files = await (await api.get(`/api/v1/items/${item.id}/files`)).json();
			if ((files as { path: string }[]).some((f) => file.test(f.path)))
				return { work, item: item.id };
		}
	}
	throw new Error(`no ${kind} in a file called ${file}`);
}

const place = async (api: APIRequestContext, item: number) =>
	(await api.get(`/api/v1/items/${item}/progress`)).json();

async function setPlace(api: APIRequestContext, item: number, data: object) {
	const answer = await api.put(`/api/v1/items/${item}/progress`, { headers, data });
	expect(answer.ok(), await answer.text()).toBe(true);
}

const halfway = (updated_at: number) => ({
	locator: { href: '', locations: { totalProgression: 0.5 } },
	percent: 50,
	updated_at
});

const away = (page: Page, url: string, method = 'GET') =>
	page.route(url, (route) =>
		route.request().method() === method
			? route.fulfill({ status: 503, json: { error: 'server_busy', message: 'busy' } })
			: route.fallback()
	);

const player = (page: Page) => page.getByTestId('mini-player');
const button = (page: Page, name: string) =>
	player(page).getByRole('button', { name, exact: true });

/** "Listen" or "Continue" on the book's page. */
async function listen(page: Page, work: number) {
	await page.goto(`/works/${work}`);
	await page
		.getByRole('button', { name: /^(Listen|Continue)/ })
		.first()
		.click();
}

// --- books ---

/** The frame the chapter is in: the newest, while one takes the place of another. */
const chapter = (page: Page) =>
	page
		.frames()
		.filter((f) => f.url().startsWith('blob:'))
		.at(-1);

/** Open `book` in place of a real one; `bare`: as if the page had no Content-Security-Policy. */
async function openHostile(browser: Browser, book: Buffer, bare: boolean) {
	const context = await browserOf(browser);
	const { item } = await find(context.request, /pg11/, 'epub');
	const outside: string[] = [];
	await context.route(/evil\.example/, (route) => {
		outside.push(route.request().url());
		return route.fulfill({
			contentType: 'text/html',
			body: '<title>x</title><script>document.title = `opener ${window.opener}`</script>'
		});
	});
	const page = await context.newPage();
	await page.route('**/api/v1/files/*/content', (route) => route.fulfill({ body: book }));
	// From its start, wherever the real book was left.
	await page.route(`**/items/${item}/progress`, (route) => route.fulfill({ json: null }));
	if (bare)
		await page.route(`**/read/${item}*`, async (route) => {
			const answer = await route.fetch();
			const html = await answer.text();
			const without = html.replace(/<meta http-equiv="content-security-policy"[^>]*>/i, '');
			expect(without.length).toBeLessThan(html.length);
			await route.fulfill({ response: answer, body: without });
		});
	await page.goto(`/read/${item}`);
	await expect(page.getByTestId('epub-reader')).toBeVisible();
	return { context, page, outside };
}

const shown = (page: Page) =>
	expect.poll(async () => {
		const frame = chapter(page);
		return frame?.evaluate(() => document.body?.textContent).catch(() => 'on its way');
	});
const pwned = (page: Page) => page.evaluate(() => (window as { PWNED?: string }).PWNED);

/** Press every link that still leads somewhere. */
async function pressLinks(page: Page) {
	await chapter(page)!.evaluate(() => {
		const leads = (a: Element) => [...a.attributes].some((x) => x.name.endsWith('href'));
		for (const a of [...document.querySelectorAll('a')].filter(leads))
			a.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
	});
}

for (const bare of [false, true]) {
	const how = bare ? 'the cleaning alone' : 'the policy of the page';
	test(`nothing of a hostile EPUB runs: ${how}`, async ({ browser }) => {
		const { context, page } = await openHostile(browser, hostileEpub(), bare);
		for (let i = 0; i < HOSTILE_TYPES.length; i += 1) {
			if (i > 0) {
				await page.getByRole('button', { name: 'Contents' }).click();
				await page.getByRole('button', { name: `Chapter ${i}`, exact: true }).click();
			}
			await shown(page).toContain(`HELLO from chapter ${i}`);
			await pressLinks(page);
			expect(await pwned(page), HOSTILE_TYPES[i]).toBeUndefined();
			const active = 'script, form, [onerror], [onload]';
			expect(await chapter(page)!.locator(active).count(), HOSTILE_TYPES[i]).toBe(0);
		}
		await context.close();
	});

	test(`nothing of a hostile MOBI runs: ${how}`, async ({ browser }) => {
		const { context, page } = await openHostile(browser, hostileMobi(), bare);
		await shown(page).toContain('HELLO from mobi');
		await pressLinks(page);
		expect(await pwned(page)).toBeUndefined();
		expect(await chapter(page)!.locator('script, form, [onerror], [onload]').count()).toBe(0);
		await context.close();
	});
}

test('a link of an image map opens outside, without access to the page, and the chapter stays', async ({
	browser
}) => {
	const { context, page, outside } = await openHostile(browser, hostileEpub(), false);
	await shown(page).toContain('HELLO from chapter 0');
	const opened = context.waitForEvent('page');
	await chapter(page)!.evaluate(() => document.querySelector('area')!.click());
	const popup = await opened;
	await expect(popup).toHaveTitle('opener null');
	expect(outside).toEqual(['https://evil.example/area']);
	await shown(page).toContain('HELLO from chapter 0');
	await context.close();
});

test('closing a footnote gives the focus back to its link', async ({ browser }) => {
	const { context, page } = await openHostile(browser, notesEpub(), false);
	await shown(page).toContain('A marked note');
	await chapter(page)!.locator('a').first().focus();
	await page.keyboard.press('Enter');
	await expect(page.getByTestId('note-popup')).toBeFocused();
	await page.keyboard.press('Escape');
	await expect(page.getByTestId('note-popup')).toBeHidden();
	expect(await chapter(page)!.evaluate(() => document.activeElement?.getAttribute('href'))).toBe(
		'#fn1'
	);
	await context.close();
});

test('a note typed on a highlight is kept, however its popup is closed', async ({ browser }) => {
	const { context, page } = await openHostile(browser, notesEpub(), false);
	await shown(page).toContain('A marked note');
	const { item } = await find(context.request, /pg11/, 'epub');
	const popup = page.getByTestId('selection-popup');
	const notes = async () =>
		(await (await context.request.get(`/api/v1/items/${item}/annotations`)).json())
			.map((a: { note: string | null }) => a.note)
			.filter((note: string | null) => note?.startsWith('typed'))
			.sort();
	for (const [nth, close] of [
		() => popup.getByRole('button', { name: 'Close' }).click(),
		() => page.keyboard.press('Escape')
	].entries()) {
		await chapter(page)!.evaluate((n) => {
			const words = document.querySelectorAll('p')[n + 2];
			getSelection()!.selectAllChildren(words);
		}, nth);
		await popup.getByRole('button', { name: 'Note', exact: true }).click();
		await expect(popup.locator('textarea')).toBeFocused();
		await page.keyboard.type(`typed ${nth}`);
		await close();
		await expect(popup).toBeHidden();
		await expect.poll(async () => (await notes()).at(-1)).toBe(`typed ${nth}`);
	}
	// This book is the tests' own: what was made here does not stay.
	const all = await (await context.request.get(`/api/v1/items/${item}/annotations`)).json();
	for (const a of all as { id: string; note: string | null }[])
		if (a.note?.startsWith('typed'))
			await context.request.delete(`/api/v1/annotations/${a.id}`, { headers });
	await context.close();
});

// --- places ---

test('a place that cannot be read is not taken for a book never opened', async ({ browser }) => {
	const context = await browserOf(browser);
	const { item } = await find(context.request, /pg11/, 'epub');
	await setPlace(context.request, item, halfway(now()));
	const page = await context.newPage();
	await away(page, `**/items/${item}/progress`);
	await page.goto(`/read/${item}`);
	await expect(page.getByRole('alert')).toContainText('The server is busy');
	await expect(page.getByTestId('epub-reader')).toHaveCount(0);
	await page.unroute(`**/items/${item}/progress`);
	await page.getByRole('button', { name: 'Try again' }).click();
	await expect(page.locator('.pct')).toHaveText(/^(49|5\d)%$/);
	expect((await place(context.request, item)).percent).toBe(50);
	await context.close();
});

test('a paused audiobook does not put an old place over that of another device', async ({
	browser
}) => {
	const context = await browserOf(browser);
	const { item, work } = await find(context.request, /raven/i, 'audio');
	const at = (position_s: number) => ({
		locator: { type: 'audio', position_s },
		percent: 10,
		position_s,
		updated_at: now()
	});
	await setPlace(context.request, item, at(20));
	const stored = async () => (await place(context.request, item)).position_s as number;
	const page = await context.newPage();
	const heard = async () => Number(await page.locator('.seek input').inputValue());
	await listen(page, work);
	await expect.poll(heard).toBeGreaterThan(20);
	await button(page, 'Pause').click();
	await expect.poll(stored).toBeGreaterThan(20);
	// On the phone, later.
	await setPlace(context.request, item, { ...at(200), updated_at: now() + 1 });
	await page.waitForTimeout(2000);
	await page.goto('about:blank');
	await page.waitForTimeout(500);
	expect(await stored()).toBe(200);
	// Nor when the player is closed by hand.
	await listen(page, work);
	await expect.poll(heard).toBeGreaterThan(200);
	await button(page, 'Pause').click();
	await expect.poll(stored).toBeGreaterThan(200);
	await setPlace(context.request, item, { ...at(300), updated_at: now() + 1 });
	await page.waitForTimeout(2000);
	await button(page, 'Close player').click();
	await expect(player(page)).toHaveCount(0);
	expect(await stored()).toBe(300);
	await context.close();
});

test('an audiobook that cannot be fetched says so, and plays once the server is back', async ({
	browser
}) => {
	const context = await browserOf(browser);
	const { work } = await find(context.request, /raven/i, 'audio');
	const page = await context.newPage();
	await away(page, '**/api/v1/files/*/content');
	await listen(page, work);
	await expect(player(page).getByRole('alert')).toHaveText('This track cannot be played.');
	await page.unroute('**/api/v1/files/*/content');
	await button(page, 'Play').click();
	await expect(button(page, 'Pause')).toBeVisible();
	await expect(player(page).getByRole('alert')).toHaveCount(0);
	await context.close();
});

// --- one browser, several people ---

test('a page left open writes nothing for the next person who signs in', async ({ browser }) => {
	const context = await browserOf(browser);
	const api = context.request;
	const made = await api.post('/api/v1/users', { headers, data: { ...other, role: 'user' } });
	expect([201, 409], await made.text()).toContain(made.status());
	const { item } = await find(api, /pg11/, 'epub');
	await setPlace(api, item, halfway(now()));
	const page = await context.newPage();
	await page.goto(`/read/${item}`);
	await expect(page.locator('.pct')).toHaveText(/^(49|5\d)%$/);
	const writes: string[] = [];
	page.on('request', (r) => r.method() !== 'GET' && writes.push(`${r.method()} ${r.url()}`));

	// The next one signs in on another tab: this browser's session is theirs.
	const tab = await context.newPage();
	await tab.goto('/');
	await tab.getByRole('button', { name: new RegExp(admin.username, 'i') }).click();
	await tab.getByRole('menuitem', { name: 'Log out' }).click();
	await tab.getByLabel('Username').fill(other.username);
	await tab.getByLabel('Password', { exact: true }).fill(other.password);
	const again = page.waitForEvent('load');
	await tab.getByRole('button', { name: 'Log in' }).click();
	await again;
	await expect(tab).not.toHaveURL(/login/);
	expect(writes).toEqual([]);
	expect(await place(context.request, item)).toBeNull();
	await context.close();
});

test('signing out while the server is away ends the session as soon as it is back', async ({
	browser
}) => {
	const context = await browserOf(browser);
	const page = await context.newPage();
	await page.goto('/');
	await page.route('**/api/v1/auth/logout', (route) => route.abort());
	await page.getByRole('button', { name: new RegExp(admin.username, 'i') }).click();
	await page.getByRole('menuitem', { name: 'Log out' }).click();
	await expect(page).toHaveURL(/login/);
	// Still away: what is behind the session is not shown.
	await page.goto('/');
	await expect(page.getByRole('alert')).toContainText('Cannot reach the server');
	await page.unroute('**/api/v1/auth/logout');
	await page.getByRole('button', { name: 'Try again' }).click();
	await expect(page).toHaveURL(/login/);
	expect((await context.request.get('/api/v1/auth/me')).status()).toBe(401);
	await context.close();
});

// --- the files of the app ---

test('a page whose files do not come has words, in the language of the reader', async ({
	browser
}) => {
	const context = await browserOf(browser);
	const page = await context.newPage();
	await page.goto('/');
	await expect(page.getByRole('link', { name: 'Journal' })).toBeVisible();
	// The server went away: the code of the next page does not come.
	await page.route('**/_app/immutable/**', (route) => route.abort());
	await page.getByRole('link', { name: 'Journal' }).click();
	await expect(page.getByRole('alert')).toContainText('This page could not be loaded');
	await page.unroute('**/_app/immutable/**');
	await page.getByRole('button', { name: 'Try again' }).click();
	await expect(page.getByRole('heading', { name: 'Journal' })).toBeVisible();
	await context.close();
});
