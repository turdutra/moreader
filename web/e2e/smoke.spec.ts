// Browser smoke test of the whole stack, one signed-in browser session for all the steps (they
// build on each other): log in, browse, search, library filter; read an EPUB and a PDF (progress
// is saved); play the MP3 audiobook in the mini player; rate, review and finish a book, then see
// it in /history and /stats; open /inbox; create and revoke an app password and fetch /opds with
// it; settings and admin; log out. Every step fails on any console error (which is where Chromium
// reports Content-Security-Policy violations) or uncaught exception.
import {
	expect,
	test,
	type APIRequestContext,
	type BrowserContext,
	type ConsoleMessage,
	type Page
} from '@playwright/test';

const baseURL = process.env.E2E_BASE_URL;
const user = process.env.E2E_ADMIN_USER ?? 'admin';
const password = process.env.E2E_ADMIN_PASSWORD ?? '';

test.use({ baseURL });
// The steps share one browser session and one server: run them in order, stop at the first failure.
test.describe.configure({ mode: 'serial' });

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

interface Ids {
	/** "Alice's Adventures in Wonderland" (EPUB) */
	aliceWork: number;
	aliceItem: number;
	pdfWork: number;
	pdfItem: number;
	/** the audiobook that is split into MP3 tracks */
	audioWork: number;
	audioItem: number;
}

interface WorkRow {
	id: number;
	title: string;
}
interface WorkItem {
	id: number;
	kind: string;
	files_count: number;
}

/** Find the items the steps need through the API (the grid's order is not something to rely on). */
async function findIds(api: APIRequestContext): Promise<Ids> {
	const list = await (await api.get('/api/v1/works?limit=100')).json();
	const details = [] as { id: number; title: string; items: WorkItem[] }[];
	for (const work of list.items as WorkRow[]) {
		details.push(await (await api.get(`/api/v1/works/${work.id}`)).json());
	}
	const pick = (
		what: string,
		found: { id: number; items: WorkItem[] } | undefined,
		kind: string
	) => {
		const item = found?.items.find((i) => i.kind === kind);
		if (!found || !item) throw new Error(`the library has no ${what}`);
		return { work: found.id, item: item.id };
	};
	const alice = pick(
		'Alice (EPUB)',
		details.find((d) => /alice/i.test(d.title)),
		'epub'
	);
	const pdf = pick(
		'PDF',
		details.find((d) => d.items.some((i) => i.kind === 'pdf')),
		'pdf'
	);
	const audio = pick(
		'audiobook with several MP3 tracks',
		details.find((d) => d.items.some((i) => i.kind === 'audio' && i.files_count > 1)),
		'audio'
	);
	return {
		aliceWork: alice.work,
		aliceItem: alice.item,
		pdfWork: pdf.work,
		pdfItem: pdf.item,
		audioWork: audio.work,
		audioItem: audio.item
	};
}

/** The signed-in user's progress row of an item (null before they read it). */
async function progressOf(page: Page, itemId: number) {
	const response = await page.request.get(`/api/v1/items/${itemId}/progress`);
	expect(response.status()).toBe(200);
	return (await response.json()) as null | {
		percent: number;
		position_s: number | null;
		locator: { locations?: { position?: number; totalProgression?: number } };
	};
}

let context: BrowserContext;
let page: Page;
let problems: string[];
let ids: Ids;
const LIBRARY_BOOKS = 6; // 5 public domain fixtures + the generated PDF

test.beforeAll(async ({ browser }) => {
	context = await browser.newContext({ baseURL });
	// The player owns a detached `new Audio()`: keep a handle on whatever element plays, so the
	// test can look at its clock instead of guessing from the UI.
	await context.addInitScript(() => {
		const play = HTMLMediaElement.prototype.play;
		HTMLMediaElement.prototype.play = function (this: HTMLMediaElement) {
			(window as unknown as { __media?: HTMLMediaElement }).__media = this;
			return play.call(this);
		};
	});
	page = await context.newPage();
	problems = watchErrors(page);
});

test.afterAll(async () => {
	await context?.close();
});

// Every step ends here: a console error or an uncaught exception fails the step that caused it.
test.afterEach(async () => {
	const seen = problems.splice(0);
	expect(seen, seen.join('\n')).toEqual([]);
});

test('log in, browse, search and filter the library', async () => {
	// --- Log in -------------------------------------------------------------------------------
	await logIn(page);
	await expect(page).toHaveURL(/\/$/);
	ids = await findIds(page.request);

	// --- The library grid: each book with a cover ----------------------------------------------
	const covers = page.getByTestId('cover');
	await expect(covers).toHaveCount(LIBRARY_BOOKS);
	await expect(page.getByRole('status').filter({ hasText: /\d+\s+books?/ })).toHaveText(
		new RegExp(`${LIBRARY_BOOKS}\\s+books`)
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
	await expect.poll(() => covers.count()).toBeLessThan(LIBRARY_BOOKS);
	await expect.poll(() => covers.count()).toBeGreaterThan(0);
	await page.getByRole('searchbox').fill('');
	await expect(page).not.toHaveURL(/q=/);
	await expect(covers).toHaveCount(LIBRARY_BOOKS);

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
	await expect(filter.locator('option')).toHaveText([
		'All libraries',
		`Books (${LIBRARY_BOOKS})`,
		'Second (0)'
	]);
	await filter.selectOption({ label: 'Second (0)' });
	await expect(page).toHaveURL(/[?&]library=\d+/);
	await expect(page.getByTestId('empty')).toBeVisible();
	await filter.selectOption({ label: `Books (${LIBRARY_BOOKS})` });
	await expect(covers).toHaveCount(LIBRARY_BOOKS);
	await filter.selectOption({ label: 'All libraries' });
	await expect(page).not.toHaveURL(/library=/);
});

test('the EPUB reader opens "Alice", turns pages and saves the progress', async () => {
	expect(await progressOf(page, ids.aliceItem)).toBeNull();
	await page.goto(`/read/${ids.aliceItem}`);
	const reader = page.getByTestId('epub-reader');
	await expect(reader).toBeVisible();
	await expect(page.getByText('Opening the book…')).toBeHidden({ timeout: 30_000 });
	await expect(page.getByRole('alert')).toHaveCount(0);
	await expect(page.getByRole('slider', { name: 'Position in the book' })).toBeEnabled();
	// The book is really drawn: foliate puts the pages in an iframe.
	await expect
		.poll(() => page.evaluate(() => document.querySelector('foliate-view') !== null))
		.toBe(true);

	// Turn pages (the arrow key is what readers use) until the position moves off 0 %.
	await page
		.locator('body')
		.click({ position: { x: 5, y: 5 } })
		.catch(() => undefined);
	for (let i = 0; i < 6; i += 1) {
		await page.keyboard.press('ArrowRight');
		await page.waitForTimeout(300);
	}
	await expect
		.poll(async () => (await progressOf(page, ids.aliceItem))?.percent ?? 0, { timeout: 20_000 })
		.toBeGreaterThan(0);
	const saved = await progressOf(page, ids.aliceItem);
	expect(saved?.locator.locations?.totalProgression ?? 0).toBeGreaterThan(0);

	// Back on the book's page: it offers to continue.
	await page.goto(`/works/${ids.aliceWork}`);
	await expect(page.getByRole('link', { name: /Continue at \d+%/ })).toBeVisible();
});

test('the PDF reader opens the generated PDF and saves the page', async () => {
	await page.goto(`/read/${ids.pdfItem}`);
	await expect(page.getByTestId('pdf-reader')).toBeVisible();
	await expect(page.getByText('Opening the PDF…')).toBeHidden({ timeout: 30_000 });
	await expect(page.getByRole('alert')).toHaveCount(0);
	const canvas = page.locator('canvas');
	await expect(canvas).toBeVisible();
	await expect(page.locator('.of')).toHaveText('/ 3');
	// Something was drawn: the canvas has non-white pixels (the text of the page).
	const inked = () =>
		canvas.evaluate((el: HTMLCanvasElement) => {
			const data = el.getContext('2d')!.getImageData(0, 0, el.width, el.height).data;
			for (let i = 0; i < data.length; i += 4) if (data[i] < 128) return true;
			return false;
		});
	await expect.poll(inked).toBe(true);

	await page.getByRole('button', { name: 'Next page' }).click();
	await expect(canvas).toHaveAttribute('aria-label', 'Page 2 of 3');
	await expect.poll(inked).toBe(true);
	await expect
		.poll(async () => (await progressOf(page, ids.pdfItem))?.locator.locations?.position, {
			timeout: 20_000
		})
		.toBe(2);
	const saved = await progressOf(page, ids.pdfItem);
	expect(saved?.percent).toBeGreaterThan(0);
});

test('the mini player plays the MP3 audiobook', async () => {
	await page.goto(`/works/${ids.audioWork}`);
	await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
	await page.getByRole('button', { name: /^(Listen|Continue at)/ }).click();
	const player = page.getByTestId('mini-player');
	await expect(player).toBeVisible();
	await expect(player.getByRole('alert')).toHaveCount(0);

	// The audio really plays: the element is on a file of the library and its clock advances.
	const audioState = () =>
		page.evaluate(() => {
			const el = (window as unknown as { __media?: HTMLMediaElement }).__media;
			return el
				? { src: el.src, time: el.currentTime, paused: el.paused, error: el.error?.code ?? null }
				: null;
		});
	await expect
		.poll(async () => (await audioState())?.time ?? 0, { timeout: 30_000 })
		.toBeGreaterThan(1);
	const played = (await audioState())!;
	expect(played.src).toMatch(/\/api\/v1\/files\/\d+\/content$/);
	expect(played.error).toBeNull();
	expect(played.paused).toBe(false);
	await expect(player.getByRole('button', { name: 'Pause' })).toBeVisible();

	// The player survives a client-side navigation to another page.
	await page.getByRole('link', { name: 'Library', exact: true }).click();
	await expect(page.getByTestId('mini-player')).toBeVisible();
	await expect
		.poll(async () => (await audioState())?.time ?? 0, { timeout: 15_000 })
		.toBeGreaterThan(played.time);

	// Pausing saves the position on the server.
	await player.getByRole('button', { name: 'Pause' }).click();
	await expect.poll(async () => (await audioState())?.paused).toBe(true);
	await expect
		.poll(async () => (await progressOf(page, ids.audioItem))?.position_s ?? 0, { timeout: 20_000 })
		.toBeGreaterThan(0);
});

test('rate, review and finish a book', async () => {
	await page.goto(`/works/${ids.aliceWork}`);
	await expect(page.getByRole('heading', { name: 'Your rating and reading' })).toBeVisible();
	const stars = page.getByRole('slider', { name: /^Your rating of / });
	await expect(stars).toHaveAttribute('aria-valuenow', '0');
	await stars.focus();
	// Each change is saved before the next one is accepted (the slider is disabled meanwhile).
	for (let i = 1; i <= 9; i += 1) {
		await page.keyboard.press('ArrowRight');
		await expect(stars).toHaveAttribute('aria-valuenow', String(i));
		await expect(stars).toHaveAttribute('aria-disabled', 'false');
	}
	await expect(stars).toHaveAttribute('aria-valuenow', '9');
	await expect
		.poll(
			async () =>
				(await (await page.request.get(`/api/v1/works/${ids.aliceWork}/review`)).json())
					?.rating_half_stars
		)
		.toBe(9);

	await page.getByLabel(/^Your review of /).fill('A fine book about a rabbit hole.');
	await page.getByRole('button', { name: 'Save review' }).click();
	await expect(page.getByText('Saved.')).toBeVisible();
	const review = await (await page.request.get(`/api/v1/works/${ids.aliceWork}/review`)).json();
	expect(review).toMatchObject({
		rating_half_stars: 9,
		body: 'A fine book about a rabbit hole.',
		private: false
	});

	await page.getByRole('button', { name: 'Mark as finished' }).click();
	const reads = page.getByRole('list', { name: 'Your reads of this book' });
	await expect(reads.getByText('Finished')).toBeVisible();
	const list = await (await page.request.get(`/api/v1/works/${ids.aliceWork}/reads`)).json();
	expect(list).toHaveLength(1);
	expect(list[0].status).toBe('finished');
});

test('history and stats show the finished book', async () => {
	await page.goto('/history');
	await expect(page.getByRole('heading', { name: 'Reading history', level: 1 })).toBeVisible();
	await expect(page.getByRole('status').filter({ hasText: /\d+ reads?/ })).toHaveText('1 read');
	await expect(page.getByRole('link', { name: /Alice/ })).toBeVisible();

	await page.goto('/stats');
	await expect(page.getByRole('heading', { name: 'Reading stats', level: 1 })).toBeVisible();
	await page.getByRole('button', { name: 'All time' }).click();
	const total = (label: string) =>
		page.locator('dl.totals .card').filter({ has: page.getByText(label, { exact: true }) });
	await expect(total('Books finished').locator('dd').first()).toHaveText('1');
	await expect(total('Average rating').locator('dd').first()).toContainText('4.5');
	await expect(total('Average rating')).toContainText('1 rating');
	// The charts are drawn (no empty-state card).
	await expect(page.getByRole('heading', { name: 'Nothing to count yet' })).toHaveCount(0);
});

test('the inbox opens for an admin', async () => {
	await page.goto('/inbox');
	await expect(page.getByRole('heading', { name: 'Inbox', level: 1 })).toBeVisible();
	// Matching is off in this server and there is no network: nothing to review, and no error.
	await expect(page.getByText('Loading…')).toBeHidden();
	await expect(page.getByRole('alert')).toHaveCount(0);
	await expect(page.getByText(/Nothing to review|\d+ books? to review/)).toBeVisible();
});

test('settings: create and revoke an app password, and use it on /opds', async ({ playwright }) => {
	await page.goto('/settings');
	await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
	await expect(page.getByRole('heading', { name: 'My devices' })).toBeVisible();
	await expect(page.getByRole('heading', { name: 'Apps and devices' })).toBeVisible();

	await page.getByLabel('Name').fill('E2E reader');
	await page.getByLabel('Works for').selectOption('any');
	await page.getByRole('button', { name: 'Create app password' }).click();
	const fresh = page.getByRole('status').filter({ hasText: 'shown only once' });
	await expect(fresh).toBeVisible();
	const secret = (await fresh.locator('dd code').last().innerText()).trim();
	expect(secret).toMatch(/^[a-z0-9 -]{16,}$/i);
	const password = secret.replace(/\s+/g, '');
	await expect(page.getByRole('listitem').filter({ hasText: 'E2E reader' })).toBeVisible();

	// A separate client (no cookies) with HTTP Basic, like an OPDS reading app.
	const apiBase = process.env.E2E_BASE_URL ?? '';
	const opds = await playwright.request.newContext({
		baseURL: apiBase,
		httpCredentials: { username: user, password, send: 'always' }
	});
	try {
		const root = await opds.get('/opds');
		expect(root.status(), await root.text()).toBe(200);
		expect(root.headers()['content-type']).toContain('atom+xml');
		const xml = await root.text();
		expect(xml).toMatch(/^<\?xml/);
		expect(xml).toContain('<feed');
		const all = await opds.get('/opds/all');
		expect(all.status()).toBe(200);
		expect(await all.text()).toContain('Alice');
		// The account password is never accepted there.
		const wrong = await playwright.request.newContext({
			baseURL: apiBase,
			httpCredentials: {
				username: user,
				password: process.env.E2E_ADMIN_PASSWORD ?? '',
				send: 'always'
			}
		});
		expect((await wrong.get('/opds')).status()).toBe(401);
		await wrong.dispose();

		// Revoke it: the app password stops working at once.
		await page.getByRole('button', { name: /Revoke E2E reader/ }).click();
		await expect(page.getByRole('listitem').filter({ hasText: 'E2E reader' })).toHaveCount(0);
		expect((await opds.get('/opds')).status()).toBe(401);
	} finally {
		await opds.dispose();
	}
});

// TODO(after the ADR 0014 server merge): add steps for the organisation features, against the real
// server: hide a book from its card menu and see it come back with "Show hidden"; select two books in
// the library and add them to a new folder; open /folders/{id} and reorder a reading list; build a
// filter, see the live count, save it as a smart folder; bookmark a comic page; set a user's library
// access in /admin. They need the new endpoints, so they cannot pass before the server part is merged
// (the pages above are written not to call them on a server without `features` in /api/v1/info).

test('admin, then log out', async () => {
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
});
