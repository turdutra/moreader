// What a page loads and asks for when it is opened in a browser that has nothing yet: the files of the
// real build from the real server. After the smoke test (by name): it only reads. The budgets leave room
// for a feature or two; one that is passed means that something comes along that could wait until it is
// opened (`lib/components/Lazy.svelte`, `readers` in routes/read).
import { expect, test, type Browser, type BrowserContext, type Page } from '@playwright/test';
import { tinyPng } from './global-setup';

const baseURL = process.env.E2E_BASE_URL;
const credentials = {
	username: process.env.E2E_ADMIN_USER ?? 'admin',
	password: process.env.E2E_ADMIN_PASSWORD ?? ''
};

interface Opened {
	page: Page;
	/** Paths asked for under /api/v1, in order. */
	api: string[];
	/** The script files of the app, and their size on the way, in KB. */
	files: number;
	kilobytes: number;
}

async function signedIn(browser: Browser): Promise<BrowserContext> {
	const context = await browser.newContext({ baseURL });
	const headers = { 'X-Requested-With': 'moreader' };
	const login = await context.request.post('/api/v1/auth/login', { headers, data: credentials });
	expect(login.status(), await login.text()).toBe(200);
	// Not the page a new account sees first.
	const done = { headers, data: { setup_done: true } };
	expect((await context.request.patch('/api/v1/me/settings', done)).ok()).toBe(true);
	return context;
}

/** Open `path` in a new browser, signed in, and wait until nothing is asked for any more. */
async function open(
	browser: Browser,
	path: string,
	ready: string,
	prepare: (page: Page) => Promise<void> = async () => {}
): Promise<Opened> {
	const context = await signedIn(browser);
	const page = await context.newPage();
	await prepare(page);
	const api: string[] = [];
	const sizes: Promise<number>[] = [];
	page.on('request', (request) => {
		const [, asked] = request.url().split('/api/v1');
		if (asked) api.push(asked);
	});
	page.on('requestfinished', (request) => {
		if (/\/_app\/.*\.js$/.test(request.url()))
			sizes.push(request.sizes().then((s) => s.responseBodySize));
	});
	await page.goto(path);
	await expect(page.locator(ready).first()).toBeVisible();
	// The readers ask for some things a moment after the book is there.
	await page.waitForTimeout(1000);
	await page.waitForLoadState('networkidle');
	const bytes = (await Promise.all(sizes)).reduce((sum, n) => sum + n, 0);
	return { page, api, files: sizes.length, kilobytes: Math.round(bytes / 1024) };
}

/** A book that there is in one format only. */
async function only(browser: Browser, kind: string): Promise<{ item: number; work: number }> {
	const context = await signedIn(browser);
	try {
		const list = await (await context.request.get('/api/v1/works?limit=100')).json();
		for (const { id: work } of list.items as { id: number }[]) {
			const detail = await (await context.request.get(`/api/v1/works/${work}`)).json();
			const kinds = detail.items.map((i: { kind: string }) => i.kind);
			if (kinds.length > 0 && kinds.every((k: string) => k === kind))
				return { item: detail.items[0].id, work };
		}
	} finally {
		await context.close();
	}
	throw new Error(`no book that is only ${kind}`);
}

test('the library: script within its budget, the settings beside the user', async ({ browser }) => {
	const first = await open(browser, '/', 'main h1');
	await expect(first.page).toHaveURL('/');
	expect(first.kilobytes).toBeGreaterThan(50);
	expect(first.kilobytes).toBeLessThanOrEqual(125);
	expect(first.files).toBeLessThanOrEqual(32);
	// Who was signed in the last time is asked for the settings at once.
	const asked: string[] = [];
	first.page.on('request', (r) => asked.push(r.url().split('/api/v1')[1] ?? ''));
	const user = first.page.waitForResponse('**/api/v1/auth/me');
	await first.page.reload();
	await user;
	expect(asked).toContain('/me/settings');
	await first.page.context().close();
});

test('an ebook: no other reader, nothing asked for an audiobook it does not have', async ({
	browser
}) => {
	const { item } = await only(browser, 'epub');
	const book = await open(browser, `/read/${item}`, 'foliate-view');
	// pdf.js alone is 110 KB.
	expect(book.kilobytes).toBeLessThanOrEqual(190);
	expect(book.api.filter((p) => p.includes('/in-step'))).toEqual([]);
	// The list of fonts is for the settings.
	expect(book.api).not.toContain('/me/fonts');
	const fonts = book.page.waitForRequest('**/api/v1/me/fonts');
	await book.page.getByRole('button', { name: 'Aa' }).click();
	await fonts;
	// Nothing is asked for twice.
	expect(new Set(book.api).size).toBe(book.api.length);
	await book.page.context().close();
});

test('an ebook that is an audiobook too: where they go together is asked for once', async ({
	browser
}) => {
	const { item, work } = await only(browser, 'epub');
	const audio = 999_999;
	const book = await open(browser, `/read/${item}`, 'foliate-view', async (page) => {
		// As if the book had a recording, prepared sentence by sentence.
		await page.route(`**/api/v1/works/${work}`, async (route) => {
			const response = await route.fetch();
			const json = await response.json();
			json.items.push({ ...json.items[0], id: audio, kind: 'audio' });
			await route.fulfill({ response, json });
		});
		await page.route('**/in-step?*', (route) =>
			route.fulfill({
				json: {
					level: 2,
					ebook_item_id: item,
					audio_item_id: audio,
					anchors: [
						[0, 0, 0],
						[600, 0, 1]
					],
					chapters: ['one.xhtml'],
					titles: [],
					made_at: 1
				}
			})
		);
	});
	await expect(book.page.getByTestId('listen-toggle')).toBeVisible();
	expect(book.api.filter((p) => p.includes('/in-step'))).toHaveLength(1);
	await book.page.context().close();
});

test('a comic: the page on screen is there before the next ones are asked for', async ({
	browser
}) => {
	const { item } = await only(browser, 'pdf');
	const events: string[] = [];
	const comic = await open(
		browser,
		`/read/${item}`,
		'[data-testid=comic-reader] img',
		async (page) => {
			// As if the book were a comic of ten pages on a slow line.
			await page.route(`**/api/v1/items/${item}`, async (route) => {
				const response = await route.fetch();
				await route.fulfill({ response, json: { ...(await response.json()), kind: 'comic' } });
			});
			await page.route(`**/api/v1/items/${item}/pages`, (route) =>
				route.fulfill({
					json: {
						item_id: item,
						pages: Array.from({ length: 10 }, (_, index) => ({ index, width: 60, height: 90 }))
					}
				})
			);
			await page.route(`**/api/v1/items/${item}/pages/*`, async (route) => {
				const index = /pages\/(\d+)/.exec(route.request().url())![1];
				events.push(`asked ${index}`);
				await new Promise((done) => setTimeout(done, 300));
				events.push(`there ${index}`);
				await route.fulfill({ body: tinyPng(60, 90, [200, 40, 40]), contentType: 'image/png' });
			});
		}
	);
	await expect.poll(() => events.filter((e) => e.startsWith('there')).length).toBeGreaterThan(3);
	expect(events.slice(0, 2)).toEqual(['asked 0', 'there 0']);
	await comic.page.context().close();
});

test('a book page and the Journal: the dialogs come when they are opened', async ({ browser }) => {
	const { work } = await only(browser, 'epub');
	const book = await open(browser, `/works/${work}`, 'article h1');
	expect(book.kilobytes).toBeLessThanOrEqual(130);
	expect(book.api.filter((p) => p.includes('/in-step'))).toEqual([]);
	await book.page.context().close();
	// An empty one: the picture of a clipping from a PDF needs pdf.js, whatever the page brings.
	const journal = await open(browser, '/journal', 'h1', (page) =>
		page.route('**/api/v1/me/journal?*', async (route) => {
			const response = await route.fetch();
			const none = { items: [], clipped: [], reading_now: [], reviews_without_read: [], total: 0 };
			await route.fulfill({ response, json: { ...(await response.json()), ...none } });
		})
	);
	expect(journal.kilobytes).toBeLessThanOrEqual(125);
	await journal.page.context().close();
});

test('a dialog whose file does not come says so; after an update the page starts anew', async ({
	browser
}) => {
	const { work } = await only(browser, 'epub');
	const { page } = await open(browser, `/works/${work}`, 'article h1');
	const choose = async () => {
		await page.getByRole('button', { name: 'Book menu' }).click();
		await page.getByRole('menuitem', { name: 'Edit details…' }).click();
	};
	let loads = 0;
	page.on('load', () => (loads += 1));
	const files = '**/_app/immutable/**';
	await page.route(files, (route) => route.fulfill({ status: 404, body: '' }));
	await choose();
	const problem = page.getByRole('alert').filter({ hasText: 'Try again' });
	await expect(problem).toBeVisible();
	expect(loads).toBe(0);

	// The server was updated: it has other files now.
	await page.route('**/_app/version.json', async (route) => {
		await page.unroute(files);
		await route.fulfill({ json: { version: 'the next one' } });
	});
	await problem.getByRole('button').click();
	await expect.poll(() => loads).toBe(1);
	await page.unroute('**/_app/version.json');
	await expect(page.locator('article h1')).toBeVisible();
	await choose();
	await expect(page.getByRole('dialog')).toBeVisible();
	await page.context().close();
});

test('a browser loads the texts of its own language only', async ({ browser }) => {
	const first = await open(browser, '/', 'h1');
	const texts = await first.page.evaluate(async () => {
		const scripts = performance
			.getEntriesByType('resource')
			.map((e) => e.name)
			.filter((name) => /\/_app\/.*\.js$/.test(name));
		const found = await Promise.all(scripts.map(async (s) => (await fetch(s)).text()));
		const withText = (wanted: string) => found.filter((text) => text.includes(wanted)).length;
		return { en: withText('Not in your library'), pt: withText('Não está na sua biblioteca') };
	});
	expect(texts).toEqual({ en: 1, pt: 0 });
	await first.page.context().close();
});
