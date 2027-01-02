// Browser smoke test of the whole stack, one signed-in browser session for all the steps (they
// build on each other): log in, browse, search, library filter; read an EPUB and a PDF (progress
// is saved); play the MP3 audiobook in the mini player; rate, review and finish a book, then see
// it in the Journal (/history and /stats lead there); open /inbox; create and revoke an app password and fetch /opds with
// it; the organisation features of ADR 0014 and 0036 (hide and unhide, shelves, reading lists, saved
// filters, genres and tags,
// comic bookmarks, what a restricted user may see, no send-to-e-reader without SMTP); settings and
// admin; an invite link that makes one account; log out. Every step fails on any console error (which is where Chromium reports
// Content-Security-Policy violations) or uncaught exception.
import {
	expect,
	test,
	type APIRequestContext,
	type BrowserContext,
	type Locator,
	type ConsoleMessage,
	type Frame,
	type Page
} from '@playwright/test';
import { notesEpub } from './global-setup';

const baseURL = process.env.E2E_BASE_URL;
const user = process.env.E2E_ADMIN_USER ?? 'admin';
const password = process.env.E2E_ADMIN_PASSWORD ?? '';

test.use({ baseURL });
// The steps share one browser session and one server: run them in order, stop at the first failure.
test.describe.configure({ mode: 'serial' });

/**
 * Console errors and page exceptions seen so far. `expected` says which console errors a step is
 * meant to cause (Chromium logs every failed request, also a 404 the page handles).
 */
function watchErrors(
	page: Page,
	expected: (text: string, url: string) => boolean = () => false
): string[] {
	const problems: string[] = [];
	page.on('console', (message: ConsoleMessage) => {
		if (message.type() !== 'error') return;
		const url = message.location().url;
		// Not signed in yet: the app asks /auth/me and gets 401, which Chromium logs. Expected.
		if (/status of 401/.test(message.text()) && url.endsWith('/api/v1/auth/me')) return;
		if (expected(message.text(), url)) return;
		problems.push(`console.error: ${message.text()} (${url})`);
	});
	// The app never uses the browser's own dialogs (confirmations are in the page).
	page.on('dialog', (dialog) => {
		problems.push(`native ${dialog.type()} dialog: ${dialog.message()}`);
		void dialog.dismiss();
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

/** Fill in the login form of a visitor without a session. */
async function submitLogin(page: Page, username: string, secret: string) {
	await page.goto('/');
	await expect(page).toHaveURL(/\/login/);
	await page.getByLabel('Username').fill(username);
	await page.getByLabel('Password').fill(secret);
	await page.getByRole('button', { name: 'Log in' }).click();
}

/** A new account is shown the first-login setup (ADR 0025): skip it if it is there. */
async function skipSetup(page: Page) {
	const skip = page.getByRole('button', { name: 'Skip' });
	const library = page.getByRole('heading', { name: 'Library', level: 1 });
	await expect(skip.or(library).first()).toBeAttached();
	if (await skip.isVisible()) await skip.click();
	await expect(library).toBeAttached();
}

async function logIn(page: Page, username = user, secret = password) {
	await submitLogin(page, username, secret);
	await skipSetup(page);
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

/** Put a saved position on the server, as another reading session would have, and read it back. */
async function setProgress(
	on: Page,
	itemId: number,
	position: { locator: object; percent: number; position_s?: number }
) {
	const response = await on.request.put(`/api/v1/items/${itemId}/progress`, {
		headers: CSRF,
		data: { ...position, updated_at: Math.floor(Date.now() / 1000) }
	});
	expect(response.status(), await response.text()).toBe(200);
	return progressOf(on, itemId);
}

/** A rotated phone: the layout changes, the reader does not. */
async function rotate(on: Page) {
	const size = on.viewportSize()!;
	await on.setViewportSize({ width: size.height, height: size.width });
	await on.waitForTimeout(600);
	await on.setViewportSize(size);
	await on.waitForTimeout(600);
}

async function newClipping(on: Page, itemId: number, data: object): Promise<string> {
	const made = await on.request.post(`/api/v1/items/${itemId}/clippings`, { headers: CSRF, data });
	expect(made.status(), await made.text()).toBe(201);
	return (await made.json()).id as string;
}

/** Open the dialog of the Library's Filter button. */
async function openFilter(on: Page) {
	await on.getByRole('button', { name: /^Filter( \(\d+\))?$/ }).click();
	const dialog = on.getByRole('dialog', { name: 'Filters' });
	await expect(dialog).toBeVisible();
	return dialog;
}

/** Tick or untick choices in the dialog and apply them. */
async function filterBy(on: Page, set: Record<string, boolean>) {
	const dialog = await openFilter(on);
	for (const [name, checked] of Object.entries(set)) {
		await dialog.getByRole('checkbox', { name, exact: true }).setChecked(checked);
	}
	await dialog.getByRole('button', { name: 'Apply', exact: true }).click();
	await expect(dialog).toHaveCount(0);
}

/** "Make default" and "Save this filter" are in the menu of the Filter dialog. */
async function filterMenu(dialog: Locator, entry: string) {
	await dialog.getByRole('button', { name: 'More actions' }).click();
	await dialog.getByRole('menuitem', { name: entry }).click();
}

/** Longer than the saver waits before it sends (1.5 s). */
const SAVE_WAIT_MS = 2500;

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
	// One library: no library to choose from yet.
	let dialog = await openFilter(page);
	await expect(dialog.getByRole('group', { name: 'Location', exact: true })).toHaveCount(0);
	await dialog.getByRole('button', { name: 'Close' }).click();

	// The line above the books says what is listed and carries the Sort button.
	const heading = page.getByTestId('list-heading');
	await expect(heading.getByRole('heading', { name: 'All books' })).toBeVisible();
	await expect(heading.getByRole('button', { name: /^Sort: Title/ })).toBeVisible();

	// --- Search narrows the grid ---------------------------------------------------------------
	await page.getByRole('searchbox').fill('raven');
	await expect(heading.getByRole('heading', { name: 'Results' })).toBeVisible();
	await expect(page).toHaveURL(/[?&]q=raven/);
	await expect(covers.first()).toBeVisible();
	await expect.poll(() => covers.count()).toBeLessThan(LIBRARY_BOOKS);
	await expect.poll(() => covers.count()).toBeGreaterThan(0);
	// The ✕ inside the field empties it and leaves the cursor there.
	await page.getByRole('button', { name: 'Clear search' }).click();
	await expect(page.getByRole('searchbox')).toBeFocused();
	await expect(page).not.toHaveURL(/q=/);
	await expect(covers).toHaveCount(LIBRARY_BOOKS);
	await expect(heading.getByRole('heading', { name: 'All books' })).toBeVisible();

	// --- The library filter appears with a second library --------------------------------------
	const extra = process.env.E2E_EXTRA_LIBRARY ?? '';
	const created = await page.request.post('/api/v1/libraries', {
		headers: { 'X-Requested-With': 'moreader' },
		data: { name: 'Second', root: extra }
	});
	expect(created.status(), await created.text()).toBe(201);
	await page.reload();
	await expect(covers).toHaveCount(LIBRARY_BOOKS);
	dialog = await openFilter(page);
	const libraries = dialog.getByRole('group', { name: 'Location', exact: true });
	// Closed until asked for.
	await expect(libraries.getByRole('checkbox')).toHaveCount(0);
	await libraries.getByRole('button', { name: 'Choose: Location' }).click();
	await expect(libraries.getByRole('checkbox')).toHaveCount(2);
	await libraries.getByRole('checkbox', { name: 'Second 0' }).check();
	await dialog.getByRole('button', { name: 'Apply', exact: true }).click();
	await expect(page).toHaveURL(/[?&]library=\d+/);
	await expect(page.getByTestId('empty')).toBeVisible();
	dialog = await openFilter(page);
	await dialog.getByRole('button', { name: 'Choose: Location' }).click();
	await dialog.getByRole('checkbox', { name: 'Second 0' }).uncheck();
	await dialog.getByRole('checkbox', { name: `Books ${LIBRARY_BOOKS}` }).check();
	await dialog.getByRole('button', { name: 'Apply', exact: true }).click();
	await expect(covers).toHaveCount(LIBRARY_BOOKS);
	// The line names what is on, and takes it off.
	const line = page.getByTestId('active-filters');
	await expect(line).toContainText('Books');
	await line.getByRole('button', { name: 'Clear' }).click();
	await expect(page).not.toHaveURL(/library=/);
	await expect(line).toHaveCount(0);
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

	// Back on the book's page through the reader's own link (no page reload): it offers to continue.
	await page.getByRole('link', { name: 'Back to the book' }).click();
	await expect(page).toHaveURL(new RegExp(`/works/${ids.aliceWork}`));
	await expect(page.getByRole('link', { name: /Continue at \d+%/ })).toBeVisible();
	// The cover opens the same as that button.
	await expect(page.getByTestId('cover-open')).toHaveAttribute('href', `/read/${ids.aliceItem}`);
	// The closed book does not redraw when the window changes size afterwards (a rotated phone):
	// that used to throw from foliate's paginator, which afterEach would catch.
	const size = page.viewportSize();
	await page.setViewportSize({ width: 600, height: 800 });
	await page.waitForTimeout(300);
	if (size) await page.setViewportSize(size);
	await page.waitForTimeout(300);
});

test('search inside the open book (no server part)', async () => {
	await page.goto(`/read/${ids.aliceItem}`);
	await expect(page.getByText('Opening the book…')).toBeHidden({ timeout: 30_000 });
	await page.getByRole('button', { name: 'Search in this book' }).click();
	const search = page.getByTestId('search-panel');
	await search.getByRole('searchbox').fill('white rabbit');
	await search.getByRole('searchbox').press('Enter');
	await expect(search.getByText(/\d+ matches for “white rabbit”/)).toBeVisible({ timeout: 30_000 });
	// Jump to a match, then close the panel: its outlines go with it.
	const position = page.getByRole('slider', { name: 'Position in the book' });
	const before = await position.inputValue();
	await search.locator('ol li button').nth(2).click();
	await expect(search.locator('ol li button').nth(2)).toHaveAttribute('aria-current', 'true');
	// A later test opens the book there: the place is kept once its page is on screen.
	await expect.poll(() => position.inputValue()).not.toBe(before);
	await search.getByRole('searchbox').press('Escape');
	await expect(search).toHaveCount(0);
	await expect(page.getByRole('alert')).toHaveCount(0);
});

// TODO(reader 2): once the server has ADR 0020, add steps for highlights (select, colour, note,
// Notes panel, Markdown export), ebook and audio bookmarks, and the dictionary popup with a
// fixture dictionary.

test('the PDF reader opens the generated PDF and saves the page', async () => {
	await page.goto(`/read/${ids.pdfItem}`);
	await expect(page.getByTestId('pdf-reader')).toBeVisible();
	await expect(page.getByText('Opening the PDF…')).toBeHidden({ timeout: 30_000 });
	await expect(page.getByRole('alert')).toHaveCount(0);
	// (the reader's own canvas: pdf.js keeps a hidden one in <body> to measure the text layer)
	const canvas = page.getByTestId('pdf-reader').locator('canvas');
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
	await page.getByTestId('cover-open').click(); // the same as Listen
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

	// A jump to a chapter can be undone.
	await player.getByRole('button', { name: 'Next chapter' }).click();
	const back = player.getByRole('button', { name: /^Back to \d/ });
	await back.click();
	await expect(back).toHaveCount(0);
});

/** Open one of the menus of the book page's button row, or its gear in the corner. */
async function openMenu(on: Page, name: string) {
	const where = name === 'Book menu' ? 'book-gear' : 'book-actions';
	await on.getByTestId(where).getByRole('button', { name, exact: true }).click();
	return on.getByRole('menu', { name });
}

test('rate, review and finish a book', async () => {
	await page.goto(`/works/${ids.aliceWork}`);
	const stars = page.getByRole('slider', { name: /^Your rating of / });
	await expect(stars).toHaveAttribute('aria-disabled', 'false');
	await expect(stars).toHaveAttribute('aria-valuenow', '0');
	const mine = async () => (await page.request.get(`/api/v1/works/${ids.aliceWork}/review`)).json();
	// The arrows only choose; nothing is saved before Enter.
	await stars.focus();
	for (let i = 1; i <= 9; i += 1) await page.keyboard.press('ArrowRight');
	await expect(stars).toHaveAttribute('aria-valuenow', '9');
	expect(await mine()).toBeNull();
	await page.keyboard.press('Enter');

	const dialog = page.getByRole('dialog', { name: 'Write a review? (optional)' });
	await expect(dialog).toBeVisible();
	await expect.poll(async () => (await mine())?.rating_half_stars).toBe(9);
	await dialog.getByRole('textbox').fill('A fine book about a rabbit hole.');
	await dialog.getByRole('button', { name: 'Save' }).click();
	await expect(dialog).toHaveCount(0);
	expect(await mine()).toMatchObject({
		rating_half_stars: 9,
		body: 'A fine book about a rabbit hole.',
		private: true
	});
	await expect(page.getByRole('region', { name: 'Your review' })).toContainText('rabbit hole');

	// Choosing the rating you have asks before clearing it.
	await expect(stars).toHaveAttribute('aria-disabled', 'false');
	await stars.press('Enter');
	const confirm = page.getByRole('group', { name: 'Confirm clearing the rating' });
	await confirm.getByRole('button', { name: 'Keep it' }).click();
	await expect(confirm).toHaveCount(0);
	expect((await mine()).rating_half_stars).toBe(9);

	const status = await openMenu(page, 'Status');
	await status.getByRole('menuitemradio', { name: 'Finished' }).click();
	await expect(
		page.getByTestId('book-actions').getByRole('button', { name: 'Finished', exact: true })
	).toBeVisible();
	const list = await (await page.request.get(`/api/v1/works/${ids.aliceWork}/reads`)).json();
	expect(list).toHaveLength(1);
	expect(list[0].status).toBe('finished');
});

test('the Journal shows the finished book with its review; the old addresses lead to it', async () => {
	await page.goto('/history');
	await expect(page).toHaveURL(/\/journal$/);
	await expect(page.getByRole('heading', { name: 'Journal', level: 1 })).toBeVisible();
	const entry = page.getByTestId('journal-entry').filter({ hasText: /Alice/ });
	await expect(entry).toContainText('A fine book about a rabbit hole.');
	await expect(entry.getByRole('img', { name: /4\.5/ })).toBeVisible();
	await expect(page.getByTestId('strip-finished')).toHaveText('1');

	await page.goto('/stats');
	await expect(page).toHaveURL(/\/journal\?stats=1$/);
	const charts = page.getByTestId('stats-charts');
	await charts.getByRole('button', { name: 'All time' }).click();
	const total = (label: string) =>
		charts.locator('dl.totals .card').filter({ has: page.getByText(label, { exact: true }) });
	await expect(total('Books finished').locator('dd').first()).toHaveText('1');
	await expect(total('Average rating').locator('dd').first()).toContainText('4.5');
	await expect(total('Average rating')).toContainText('1 rating');
	await page.getByRole('button', { name: 'Hide stats' }).click();
	await expect(charts).toHaveCount(0);

	// The book page's one line opens that entry.
	await page.goto(`/works/${ids.aliceWork}`);
	await page.getByRole('region', { name: 'Your review' }).getByRole('link').click();
	await expect(page).toHaveURL(/\/journal\?read=\d+$/);
	await expect(page.getByTestId('journal-entry').filter({ hasText: /Alice/ })).toHaveClass(
		/target/
	);
});

test('the finish date is on the card and is edited there', async () => {
	await page.goto('/journal');
	const card = page.getByTestId('journal-entry').filter({ hasText: /Alice/ });
	const line = card.getByRole('button', { name: /^Finished / });
	await expect(line).toBeVisible();
	const reads = async () =>
		(await (await page.request.get(`/api/v1/works/${ids.aliceWork}/reads`)).json()) as {
			finished_on: string | null;
			date_precision: string;
		}[];
	const before = (await reads())[0];
	const save = async (mode: string) => {
		const editor = card.getByRole('form', { name: 'Finished on' });
		await editor.getByRole('radio', { name: mode }).check();
		await editor.getByRole('button', { name: 'Save' }).click();
		await expect(editor).toHaveCount(0);
	};

	await line.click();
	await save('Month and year only');
	await expect(card.getByRole('button', { name: /^Finished in / })).toBeInViewport();
	expect((await reads())[0].date_precision).toBe('month');

	// Without a date the card moves to "Earlier" and asks for one.
	await card.getByRole('button', { name: /^Finished in / }).click();
	await save("I don't remember");
	const missing = card.getByRole('button', { name: /^Add the date you finished/ });
	await expect(missing).toBeInViewport();
	await missing.click();
	await save('Exact date');
	await expect(line).toBeInViewport();
	expect((await reads())[0]).toMatchObject({
		finished_on: before.finished_on,
		date_precision: 'day'
	});

	// Reading now: the start date only, even with stars. Abandoned: its own dates, still abandoned.
	const others = await listTitles(page.request);
	const open = others.find((w) => /frankenstein/i.test(w.title))!;
	const given = others.find((w) => w.title === 'The Raven')!;
	const make = async (work: number, data: object) => {
		const made = await page.request.post(`/api/v1/works/${work}/reads`, { headers: CSRF, data });
		expect(made.status(), await made.text()).toBe(201);
		return (await made.json()).id as number;
	};
	const current = await make(open.id, { status: 'reading', started_on: '2026-01-05' });
	const dropped = await make(given.id, { status: 'abandoned', finished_on: '2026-01-20' });
	const review = `/api/v1/works/${open.id}/review`;
	await page.request.put(review, { headers: CSRF, data: { rating_half_stars: 6, body: '' } });
	await page.reload();
	const now = page.locator(`#read-${current}`);
	await expect(now).toContainText('Started 5 Jan 2026');
	await expect(now.getByRole('button', { name: /date you finished/ })).toHaveCount(0);
	const stopped = page.locator(`#read-${dropped}`);
	await stopped.getByRole('button', { name: /^Abandoned 20 Jan 2026/ }).click();
	const editor = stopped.getByRole('form', { name: 'Abandoned on' });
	await expect(editor.getByRole('radio', { name: "I don't remember" })).toHaveCount(0);
	await editor.getByRole('radio', { name: 'Month and year only' }).check();
	await editor.getByRole('button', { name: 'Save' }).click();
	await expect(stopped.getByRole('button', { name: /^Abandoned in January 2026/ })).toBeVisible();
	const after = await (await page.request.get(`/api/v1/works/${given.id}/reads`)).json();
	expect(after[0]).toMatchObject({ status: 'abandoned', date_precision: 'month' });
	await page.request.delete(review, { headers: CSRF });
	for (const id of [current, dropped]) {
		await page.request.delete(`/api/v1/reads/${id}`, { headers: CSRF });
	}
});

test('a review written from the book page of an unread book lands in the Journal editor', async () => {
	const book = (await listTitles(page.request)).find((w) => /frankenstein/i.test(w.title))!;
	await page.goto(`/works/${book.id}`);
	const menu = await openMenu(page, 'Book menu');
	await menu.getByRole('menuitem', { name: 'Write a review…' }).click();
	await expect(page).toHaveURL(new RegExp(`/journal\\?book=${book.id}&edit=1`));
	const editor = page.getByRole('form', { name: `Your review of ${book.title}` });
	await expect(editor.getByRole('group', { name: 'When did you read it?' })).toBeVisible();
	await editor.getByLabel("I don't remember").check();
	await editor.getByRole('textbox').fill('Read long ago, still good.');
	await editor.getByRole('button', { name: 'Save' }).click();

	await expect(page).toHaveURL(/\/journal\?read=\d+$/);
	const entry = page.getByTestId('journal-entry').filter({ hasText: book.title });
	await expect(entry).toContainText('Read long ago, still good.');
	await expect(page.getByRole('heading', { name: 'Earlier' })).toBeVisible();
	const reads = await (await page.request.get(`/api/v1/works/${book.id}/reads`)).json();
	expect(reads[0]).toMatchObject({ status: 'finished', date_precision: 'unknown' });

	// Back goes to the book page, which now shows the line.
	await page.goBack();
	await expect(page).toHaveURL(new RegExp(`/works/${book.id}$`));
	await expect(page.getByRole('region', { name: 'Your review' })).toContainText('still good');
});

test('a quote saved in the EPUB reader is in the book’s clippings and opens the reader at its place', async () => {
	await page.goto(`/read/${ids.aliceItem}`);
	await expect(page.getByText('Opening the book…')).toBeHidden({ timeout: 30_000 });
	const chapter = () => page.frames().find((f) => f.url().startsWith('blob:'));
	await expect.poll(() => chapter()?.locator('p').count() ?? 0).toBeGreaterThan(0);
	// The last long paragraph of the chapter on screen: not where the book is left open.
	const words = await chapter()!.evaluate(() => {
		const long = [...document.querySelectorAll('p')].filter(
			(p) => (p.textContent ?? '').trim().length > 40
		);
		const paragraph = long[long.length - 1] ?? document.querySelector('p')!;
		const range = document.createRange();
		range.selectNodeContents(paragraph);
		const selection = document.defaultView!.getSelection()!;
		selection.removeAllRanges();
		selection.addRange(range);
		return selection.toString().replace(/\s+/g, ' ').trim();
	});
	expect(words.length).toBeGreaterThan(10);
	const popup = page.getByTestId('selection-popup');
	const lookUp = popup.getByRole('button', { name: 'Look up' });
	// A paragraph is not looked up; this server has no translator.
	await expect(popup).toBeVisible();
	await expect(lookUp).toHaveCount(0);
	await expect(popup.getByRole('button', { name: 'Translate' })).toHaveCount(0);
	// One word: the button, closed until pressed.
	const select = (first: boolean) =>
		chapter()!.evaluate(
			([start, oneWord]) => {
				const paragraph = [...document.querySelectorAll('p')].find((p) =>
					(p.textContent ?? '').replace(/\s+/g, ' ').trim().startsWith(start)
				)!;
				const range = document.createRange();
				range.selectNodeContents(paragraph);
				if (oneWord) {
					const texts = document.createTreeWalker(paragraph, NodeFilter.SHOW_TEXT);
					let node = texts.nextNode() as Text;
					while (!/\p{L}{2}/u.test(node.data)) node = texts.nextNode() as Text;
					const word = /\p{L}{2,}/u.exec(node.data)!;
					range.setStart(node, word.index);
					range.setEnd(node, word.index + word[0].length);
				}
				const selection = document.defaultView!.getSelection()!;
				selection.removeAllRanges();
				selection.addRange(range);
			},
			[words.slice(0, 30), first] as const
		);
	await select(true);
	await expect(lookUp).toHaveAttribute('aria-expanded', 'false');
	await expect(popup.getByRole('region', { name: 'Dictionary' })).toHaveCount(0);
	await lookUp.click();
	await expect(lookUp).toHaveAttribute('aria-expanded', 'true');
	await expect(popup.getByRole('region', { name: 'Dictionary' })).toBeVisible();
	await lookUp.click();
	await expect(popup.getByRole('region', { name: 'Dictionary' })).toHaveCount(0);
	// The word was kept, with its sentence, for the Journal's list (ADR 0039).
	await expect
		.poll(async () => (await (await page.request.get('/api/v1/me/words')).json()).total)
		.toBe(1);
	await select(false);
	await expect(lookUp).toHaveCount(0);
	await popup.getByRole('button', { name: 'Save as clipping' }).click();
	// What is being saved, and an optional note.
	const asked = page.getByRole('dialog', { name: 'Save as clipping' });
	await expect(asked).toContainText(words.slice(0, 20));
	await asked.getByRole('button', { name: 'Save', exact: true }).click();
	const toast = page.getByTestId('clip-toast');
	await expect(toast).toContainText('Saved to your Journal');
	await expect(page.getByRole('button', { name: '1 clipping in this book' })).toBeVisible();
	await toast.getByRole('link', { name: 'View' }).click();

	await expect(page).toHaveURL(
		new RegExp(`/journal/works/${ids.aliceWork}/clippings\\?clipping=[0-9a-f-]+$`)
	);
	const card = page.getByTestId('clipping');
	await expect(card).toHaveCount(1);
	const opening = words.slice(0, 30);
	await expect(card).toContainText(opening);
	const at = new URL(page.url());
	const address = at.pathname + at.search;

	await card.getByRole('button', { name: new RegExp(opening.slice(0, 10)) }).click();
	await expect(page).toHaveURL(new RegExp(`/read/${ids.aliceItem}\\?clipping=`));
	await expect(page.getByText('Opening the book…')).toBeHidden({ timeout: 30_000 });
	await expect(page.getByRole('alert')).toHaveCount(0);
	// The quoted words are on the screen.
	await expect
		.poll(
			async () => {
				const frame = chapter();
				if (!frame) return false;
				const box = await (await frame.frameElement()).boundingBox();
				const at = await frame.evaluate((start) => {
					const p = [...document.querySelectorAll('p')].find((el) =>
						(el.textContent ?? '').replace(/\s+/g, ' ').trim().startsWith(start)
					);
					const rect = p?.getClientRects()[0];
					return rect ? { x: rect.left, y: rect.top } : null;
				}, opening);
				const size = page.viewportSize()!;
				if (!box || !at) return false;
				const x = box.x + at.x;
				return x >= -1 && x < size.width;
			},
			{ timeout: 20_000 }
		)
		.toBe(true);
	// The reader's back arrow returns to the clipping.
	await expect(page.getByRole('link', { name: 'Back to the book' })).toHaveAttribute(
		'href',
		address
	);
});

test('the looked-up word is in the Journal', async () => {
	await page.goto('/journal/words');
	const word = page.getByTestId('word');
	await expect(word).toHaveCount(1);
	await expect(word.getByRole('link', { name: 'Open in the book' })).toBeVisible();
	await word.getByRole('button', { name: 'Mark as known' }).click();
	await expect(word.getByRole('button', { name: 'Mark as not known' })).toBeVisible();
});

test('"Just look" does not move the saved position; the type can be changed', async () => {
	const middle = { locator: { href: '', locations: { totalProgression: 0.5 } }, percent: 50 };
	const saved = await setProgress(page, ids.aliceItem, middle);
	await page.goto(`/read/${ids.aliceItem}?look=1`);
	await expect(page.getByText('Opening the book…')).toBeHidden({ timeout: 30_000 });
	const banner = page.getByTestId('look-banner');
	await expect(banner).toBeVisible();
	await page.waitForTimeout(1000);
	await page.getByRole('button', { name: 'Aa' }).click();
	await page.getByLabel('Font', { exact: true }).selectOption('dyslexic');
	await page.getByRole('checkbox', { name: 'Justified' }).check();
	const chapter = () => page.frames().find((f) => f.url().startsWith('blob:'));
	// The font really loads into the book's frame (the page's CSP applies there).
	await expect
		.poll(() =>
			chapter()?.evaluate(async () => {
				await document.fonts.ready;
				return [...document.fonts].some((f) => f.status === 'loaded');
			})
		)
		.toBe(true);
	await page.getByRole('checkbox', { name: 'Justified' }).uncheck();
	await page.getByLabel('Font', { exact: true }).selectOption('book');
	await page.getByRole('button', { name: 'Aa' }).click();
	for (let i = 0; i < 3; i += 1) {
		await page.keyboard.press('ArrowRight');
		await page.waitForTimeout(300);
	}
	await page.waitForTimeout(SAVE_WAIT_MS);
	await expect(banner).toBeVisible();
	expect((await progressOf(page, ids.aliceItem))?.updated_at).toBe(saved.updated_at);
	await banner.getByRole('button', { name: 'Keep this place' }).click();
	await expect(banner).toHaveCount(0);
	await expect
		.poll(async () => (await progressOf(page, ids.aliceItem))?.updated_at)
		.toBeGreaterThan(saved.updated_at);
});

test('visiting a clipping does not move the saved position: ebook', async () => {
	const clip = (await (await page.request.get('/api/v1/me/clippings?kind=quote')).json()).items[0]
		.id as string;
	const middle = { locator: { href: '', locations: { totalProgression: 0.5 } }, percent: 50 };
	const saved = await setProgress(page, ids.aliceItem, middle);
	const opened = () => expect(page.getByText('Opening the book…')).toBeHidden({ timeout: 30_000 });

	// Opened from a link: taps, other settings and a rotation, then leaving.
	await page.goto(`/read/${ids.aliceItem}?clipping=${clip}`);
	await opened();
	const banner = page.getByTestId('visit-banner');
	await expect(banner).toBeVisible();
	// Well after the moment from which reading counts.
	await page.waitForTimeout(1000);
	await page.getByRole('button', { name: 'Aa' }).click();
	await page.getByRole('button', { name: 'Larger text' }).click();
	await page.getByRole('button', { name: 'Smaller text' }).click();
	await page.getByRole('button', { name: 'Aa' }).click();
	await rotate(page);
	await page.waitForTimeout(SAVE_WAIT_MS);
	await expect(banner).toBeVisible();
	await page.goto('/journal');
	await page.waitForTimeout(500);
	expect(await progressOf(page, ids.aliceItem)).toEqual(saved);

	// A page turn is reading on: the visit ends and the new place counts.
	await page.goto(`/read/${ids.aliceItem}?clipping=${clip}`);
	await opened();
	await page.waitForTimeout(1000);
	await page.keyboard.press('ArrowRight');
	await expect(banner).toHaveCount(0);
	await expect.poll(async () => (await progressOf(page, ids.aliceItem))?.percent).not.toBe(50);

	// Reading aloud from the visited place is reading on too.
	await setProgress(page, ids.aliceItem, middle);
	await page.goto(`/read/${ids.aliceItem}?clipping=${clip}`);
	await opened();
	await page.waitForTimeout(1000);
	await expect(banner).toBeVisible();
	const aloud = page.getByRole('button', { name: 'Read aloud' });
	await aloud.click();
	await expect(banner).toHaveCount(0);
	await expect.poll(async () => (await progressOf(page, ids.aliceItem))?.percent).not.toBe(50);
	await aloud.click();

	// A jump from inside the book, and back to where I was.
	await setProgress(page, ids.aliceItem, middle);
	await page.goto(`/read/${ids.aliceItem}`);
	await opened();
	await page.waitForTimeout(SAVE_WAIT_MS);
	// Whatever opening the book may have saved: this is where I am when I jump.
	const before = await progressOf(page, ids.aliceItem);
	await page.getByRole('button', { name: '1 clipping in this book' }).click();
	await page.getByRole('menuitem').first().click();
	await expect(banner).toBeVisible();
	await rotate(page);
	await page.waitForTimeout(SAVE_WAIT_MS);
	await banner.getByRole('button', { name: 'Back to where I was' }).click();
	await expect(banner).toHaveCount(0);
	await page.waitForTimeout(SAVE_WAIT_MS);
	await page.goto('/journal');
	await page.waitForTimeout(500);
	expect(await progressOf(page, ids.aliceItem)).toEqual(before);
});

test('notes open in place, and a jump has a way back', async () => {
	// Another book in the place of "Alice", whose positions do not reach the server.
	const content = '**/api/v1/files/*/content';
	const progress = `**/api/v1/items/${ids.aliceItem}/progress`;
	const saved: number[] = [];
	await page.route(content, (route) =>
		route.fulfill({ body: notesEpub(), contentType: 'application/epub+zip' })
	);
	await page.route(progress, async (route) => {
		if (route.request().method() !== 'PUT') return route.fulfill({ json: null });
		const body = route.request().postDataJSON() as { percent: number };
		saved.push(body.percent);
		await route.fulfill({ json: { ...body, item_id: ids.aliceItem, device_id: null } });
	});
	try {
		await page.goto(`/read/${ids.aliceItem}`);
		await expect(page.getByText('Opening the book…')).toBeHidden({ timeout: 30_000 });
		await page.waitForTimeout(1000);
		// The chapters are frames in a closed shadow root: found by their heading (one that is still
		// loading answers at the next try).
		const chapter = async (title: string): Promise<Frame> => {
			let found: Frame | undefined;
			await expect
				.poll(
					async () => {
						for (const frame of page.frames().slice(1)) {
							const heading = await frame
								.evaluate(() => document.querySelector('h1')?.textContent)
								.catch(() => null);
							if (heading === title) found = frame;
						}
						return found !== undefined;
					},
					{ message: `chapter ${title} is shown` }
				)
				.toBe(true);
			return found!;
		};
		const link = async (name: string) =>
			(await chapter('One')).getByRole('link', { name, exact: true }).click({ timeout: 10_000 });
		const popup = page.getByTestId('note-popup');
		const back = page.getByTestId('return-point');

		// The footnote the page hides: read in place, nothing moves, and there is no place to go to.
		await link('1');
		await expect(popup).toContainText('The hidden footnote.');
		await expect(popup.getByRole('button', { name: 'Go to the note' })).toHaveCount(0);
		await page.waitForTimeout(SAVE_WAIT_MS);
		expect(saved).toEqual([]);
		await expect(back).toHaveCount(0);
		await page.keyboard.press('Escape');
		await expect(popup).toHaveCount(0);

		// A raised number: the note is in another chapter, and can be gone to.
		const before = await page.locator('.reader .pct').innerText();
		await link('2');
		await expect(popup).toContainText('2. The endnote.');
		await popup.getByRole('button', { name: 'Go to the note' }).click();
		await expect(popup).toHaveCount(0);
		await chapter('Notes');
		await expect(back).toHaveText(`↩ ${before}`);
		await back.click();
		await chapter('One');
		await expect(back).toHaveCount(0);

		// An ordinary link goes there; the way back is still there after turning pages.
		await link('chapter two');
		await chapter('Two');
		await page.keyboard.press('ArrowRight');
		await page.waitForTimeout(500);
		await page.keyboard.press('ArrowRight');
		await expect.poll(() => saved.at(-1) ?? 0, { timeout: 20_000 }).toBeGreaterThan(30);
		await back.click();
		await chapter('One');
		// Going back is where the reader is now.
		await expect.poll(() => saved.at(-1), { timeout: 20_000 }).toBeLessThan(10);
	} finally {
		await page.unroute(content);
		await page.unroute(progress);
	}
});

test('a review draft survives filters, a reload and a change in another tab', async () => {
	await page.goto('/journal');
	const entry = page.getByTestId('journal-entry').filter({ hasText: /Alice/ });
	await entry.getByRole('button', { name: /Edit review/ }).click();
	const editor = entry.getByRole('form');
	await editor.getByRole('textbox').fill('Half a thought');
	await page.getByLabel('With review only').check();
	await expect(editor).toHaveCount(0);
	await expect(entry.getByTestId('draft')).toBeVisible();
	await page.reload();
	await entry.getByRole('button', { name: 'Continue writing' }).click();
	await expect(editor.getByRole('textbox')).toHaveValue('Half a thought');

	const review = `/api/v1/works/${ids.aliceWork}/review`;
	const write = (body: string) =>
		page.request.put(review, { headers: CSRF, data: { rating_half_stars: 9, body } });
	await write('Changed on the phone.');
	await editor.getByRole('button', { name: 'Save' }).click();
	await expect(editor.getByTestId('changed-elsewhere')).toContainText('Changed on the phone.');
	expect((await (await page.request.get(review)).json()).body).toBe('Changed on the phone.');
	await editor.getByRole('button', { name: 'Cancel' }).click();
	await editor.getByRole('button', { name: 'Discard' }).click();
	await expect(editor).toHaveCount(0);
	await expect(entry.getByTestId('draft')).toHaveCount(0);
	await write('A fine book about a rabbit hole.');
});

test('a linked review without a read is at the top of a long Journal', async () => {
	const books = await listTitles(page.request);
	const long = books.find((w) => /frankenstein/i.test(w.title))!;
	const loose = books.find((w) => w.title === 'The Raven')!;
	const added: number[] = [];
	for (let i = 0; i < 51; i += 1) {
		const made = await page.request.post(`/api/v1/works/${long.id}/reads`, {
			headers: CSRF,
			data: { status: 'finished', finished_on: '2020-01-01' }
		});
		expect(made.status(), await made.text()).toBe(201);
		added.push((await made.json()).id as number);
	}
	const review = `/api/v1/works/${loose.id}/review`;
	await page.request.put(review, { headers: CSRF, data: { body: 'Never dated.' } });

	await page.goto(`/journal?book=${loose.id}`);
	await expect(page.getByRole('button', { name: 'Load more' })).toBeVisible();
	const card = page.locator(`#book-${loose.id}`);
	await expect(card).toContainText('Never dated.');
	await expect(card).toBeInViewport();

	await page.request.delete(review, { headers: CSRF });
	for (const id of added) await page.request.delete(`/api/v1/reads/${id}`, { headers: CSRF });
});

test('there is no Inbox; the admin finds books that need review in the library', async () => {
	await page.goto('/');
	await expect(page.getByRole('link', { name: 'Admin', exact: true })).toBeVisible();
	await expect(page.getByRole('link', { name: /Inbox/ })).toHaveCount(0);
	// Nothing needs review on this server (matching is off), so the switch is not offered.
	await expect(page.getByLabel(/^Needs review/)).toHaveCount(0);
});

test('settings: create and revoke an app password, and use it on /opds', async ({ playwright }) => {
	await page.goto('/settings');
	await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
	// The libraries I want to see: untick the empty second one and tick it again.
	const second = page.getByRole('checkbox', { name: /^Second/ });
	await second.uncheck();
	await expect
		.poll(
			async () =>
				(await (await page.request.get('/api/v1/me/libraries')).json()).hidden_library_ids.length
		)
		.toBe(1);
	await second.check();
	await expect
		.poll(
			async () =>
				(await (await page.request.get('/api/v1/me/libraries')).json()).hidden_library_ids.length
		)
		.toBe(0);
	await expect(page.getByRole('heading', { name: 'My devices' })).toBeVisible();
	await expect(page.getByRole('heading', { name: 'Apps and devices' })).toBeVisible();

	await page.getByLabel('Name', { exact: true }).fill('E2E reader');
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

// --- Personal organisation and access control (ADR 0014) --------------------------------------

const CSRF = { 'X-Requested-With': 'moreader' };

interface WorkTitle {
	id: number;
	title: string;
}

/** Every work the signed-in user sees, by title (the API, not the grid: its order is not fixed). */
async function listTitles(api: APIRequestContext): Promise<WorkTitle[]> {
	const response = await api.get('/api/v1/works?limit=100');
	expect(response.status()).toBe(200);
	return ((await response.json()) as { items: WorkTitle[] }).items;
}

const titleOf = async (api: APIRequestContext, id: number) =>
	(await listTitles(api)).find((w) => w.id === id)?.title ?? '';

interface FolderRow {
	id: number;
	name: string;
	parent_id: number | null;
	ordered: boolean;
	kind: string;
}
const folderRows = async (api: APIRequestContext) =>
	(await (await api.get('/api/v1/collections')).json()) as FolderRow[];
const folderWorkIds = async (api: APIRequestContext, id: number) =>
	(
		(await (await api.get(`/api/v1/collections/${id}/works`)).json()) as { items: WorkTitle[] }
	).items.map((w) => w.id);

/** A shelf through the API: a normal folder, inside another when `parent` says so. */
async function newFolder(api: APIRequestContext, name: string, parent?: number): Promise<number> {
	const made = await api.post('/api/v1/collections', {
		headers: CSRF,
		data: { name, kind: 'folder', parent_id: parent ?? null }
	});
	expect(made.status(), await made.text()).toBe(201);
	return ((await made.json()) as { id: number }).id;
}

/** Open "Edit shelves" or "Edit saved filters" from the Filter dialog. */
async function manage(on: Page, what: 'Edit shelves' | 'Edit saved filters') {
	await (await openFilter(on)).getByRole('button', { name: what }).click();
	const dialog = on.getByRole('dialog', { name: what });
	await expect(dialog).toBeVisible();
	return dialog;
}

/** An entry of the library's "⋮" menu. */
async function moreAction(on: Page, name: string | RegExp) {
	await on.getByRole('button', { name: 'More actions', exact: true }).click();
	// "Select" is not "Select all (6)".
	await on.getByRole('menuitem', { name, exact: typeof name === 'string' }).click();
}

let comic: { work: number; item: number; title: string } | undefined;

test('hide a book: it disappears, "Show hidden" brings it back, unhide', async () => {
	const hiddenTitle = await titleOf(page.request, ids.aliceWork);
	expect(hiddenTitle).not.toBe('');
	const total = (await listTitles(page.request)).length;
	await page.goto('/');
	const cards = page.getByTestId('work-card');
	await expect(cards).toHaveCount(total);
	const card = cards.filter({ hasText: hiddenTitle });
	await expect(card).toHaveCount(1);

	// The card menu hides it: it leaves the grid at once, and the server remembers.
	await page.getByRole('button', { name: `Actions for ${hiddenTitle}`, exact: true }).click();
	await page.getByRole('menuitem', { name: 'Hide from my library' }).click();
	await expect(
		page.getByRole('status').filter({ hasText: `“${hiddenTitle}” is hidden from your library.` })
	).toBeVisible();
	await expect(card).toHaveCount(0);
	await expect(cards).toHaveCount(total - 1);
	const hidden = await (await page.request.get('/api/v1/me/hidden')).json();
	expect((hidden.items as WorkTitle[]).map((w) => w.id)).toEqual([ids.aliceWork]);
	expect((await listTitles(page.request)).some((w) => w.id === ids.aliceWork)).toBe(false);
	// A reload (the server's answer, not the page's memory) does not show it either.
	await page.reload();
	await expect(cards).toHaveCount(total - 1);
	await expect(page.getByTestId('hidden-badge')).toHaveCount(0);

	// "Show hidden" lists it again, marked and dimmed.
	await filterBy(page, { 'Show hidden': true });
	await expect(page).toHaveURL(/[?&]hidden=1/);
	await expect(cards).toHaveCount(total);
	await expect(card.getByTestId('hidden-badge')).toBeVisible();

	// Unhide from the same menu: the mark goes, the book stays, and it is in the plain list again.
	await page.getByRole('button', { name: `Actions for ${hiddenTitle}`, exact: true }).click();
	await page.getByRole('menuitem', { name: 'Unhide' }).click();
	await expect(
		page.getByRole('status').filter({ hasText: `“${hiddenTitle}” is back in your library.` })
	).toBeVisible();
	await expect(page.getByTestId('hidden-badge')).toHaveCount(0);
	await expect(cards).toHaveCount(total);
	expect(
		((await (await page.request.get('/api/v1/me/hidden')).json()).items as unknown[]).length
	).toBe(0);
	await filterBy(page, { 'Show hidden': false });
	await expect(page).not.toHaveURL(/hidden=/);
	await expect(cards).toHaveCount(total);
});

test('search, select all, hide, undo', async () => {
	const found = (await (await page.request.get('/api/v1/works?q=a')).json()) as { total: number };
	expect(found.total).toBeGreaterThan(1);
	await page.goto('/?q=a');
	const cards = page.getByTestId('work-card');
	await expect(cards).toHaveCount(found.total);

	// What is ticked stays over another search.
	const selection = page.getByRole('region', { name: 'Selection' });
	await cards.first().getByRole('checkbox').check();
	await page.locator('#search').fill('');
	await expect(page).not.toHaveURL(/[?&]q=/);
	await expect(selection.getByRole('status')).toHaveText('1 selected');
	await page.locator('#search').fill('a');
	await expect(cards).toHaveCount(found.total);

	await moreAction(page, `Select all (${found.total})`);
	await expect(selection.getByRole('status')).toHaveText(`${found.total} selected`);
	await moreAction(page, 'Hide from my library');
	const ask = page.getByRole('dialog', { name: `Hide ${found.total} books from your library?` });
	await ask.getByRole('button', { name: 'Hide from my library', exact: true }).click();
	await expect(cards).toHaveCount(0);
	await expect(selection).toHaveCount(0);
	// "Undo" outlives another search.
	await page.locator('#search').fill('zzzz');
	await expect(page).toHaveURL(/[?&]q=zzzz/);
	await page.locator('#search').fill('a');
	await expect(page).toHaveURL(/[?&]q=a(&|$)/);

	await page.getByRole('button', { name: 'Undo', exact: true }).click();
	await expect(cards).toHaveCount(found.total);
	const hidden = (await (await page.request.get('/api/v1/me/hidden')).json()) as { total: number };
	expect(hidden.total).toBe(0);
});

test('shelves: add by multi-select, a reading list in "My order", rename, delete', async () => {
	const all = await listTitles(page.request);
	const first = all.find((w) => w.id === ids.aliceWork)!;
	const second = all.find((w) => /frankenstein/i.test(w.title))!;
	expect(second, 'the fixtures have Frankenstein').toBeTruthy();

	// The tree of folders is gone, but what it held stays: one inside another is shown by its path.
	const fiction = await newFolder(page.request, 'Fiction');
	const fantasy = await newFolder(page.request, 'Fantasy', fiction);
	await newFolder(page.request, 'Archive');
	await page.goto('/folders');
	await expect(page).toHaveURL(/\/$/);

	// --- Two books onto "Fiction" through the library's select mode -------------------------------
	await moreAction(page, 'Select');
	await page.getByLabel(`Select ${first.title}`, { exact: true }).check();
	await page.getByLabel(`Select ${second.title}`, { exact: true }).check();
	const selection = page.getByRole('region', { name: 'Selection' });
	await expect(selection.getByRole('status')).toHaveText('2 selected');
	await moreAction(page, 'Add to shelf');
	const addDialog = page.getByRole('dialog', { name: 'Add 2 books to a shelf' });
	await expect(addDialog.getByRole('radio', { name: 'Fiction / Fantasy' })).toBeVisible();
	await addDialog.getByRole('radio', { name: 'Fiction', exact: true }).check();
	await addDialog.getByRole('button', { name: 'Add' }).click();
	await expect(
		page.getByRole('status').filter({ hasText: 'Added 2 books to Fiction.' })
	).toBeVisible();
	expect(await folderWorkIds(page.request, fiction)).toEqual([first.id, second.id]);

	// --- Make it a reading list, filter by it, put the second book first ---------------------------
	let edit = await manage(page, 'Edit shelves');
	await edit.getByRole('button', { name: 'Rename Fiction', exact: true }).click();
	await edit.getByLabel('Keep my order (reading list)').check();
	await edit.getByRole('button', { name: 'Save' }).click();
	await expect(edit.getByRole('button', { name: 'Rename Fiction', exact: true })).toBeVisible();
	await edit.getByRole('button', { name: 'Close' }).click();
	await page
		.getByRole('dialog', { name: 'Filters' })
		.getByRole('button', { name: 'Close' })
		.click();
	expect((await folderRows(page.request)).find((f) => f.id === fiction)?.ordered).toBe(true);
	await filterBy(page, { Fiction: true });
	await expect(page).toHaveURL(new RegExp(`[?&]shelf=${fiction}`));
	await expect(page.getByTestId('active-filters')).toContainText('Fiction');
	await expect(page.getByTestId('work-card')).toHaveCount(2);
	await page.getByRole('button', { name: /^Sort: / }).click();
	await page.getByRole('menuitemradio', { name: /^My order/ }).click();
	const list = page.getByRole('list', { name: 'Fiction, in my order' });
	await expect(list.getByRole('listitem')).toHaveCount(2);
	await expect(list.getByRole('listitem').first()).toContainText(first.title);
	// By keyboard.
	await page.getByRole('button', { name: `Move ${second.title} up` }).press('Enter');
	await expect(list.getByRole('listitem').first()).toContainText(second.title);
	await expect.poll(() => folderWorkIds(page.request, fiction)).toEqual([second.id, first.id]);
	await page.reload();
	await expect(list.getByRole('listitem').first()).toContainText(second.title);
	// The old address of the folder's page leads here.
	await page.goto(`/folders/${fiction}`);
	await expect(page).toHaveURL(/[?&]sort=shelf/);
	await expect(list.getByRole('listitem')).toHaveCount(2);
	await page.getByTestId('active-filters').getByRole('button', { name: 'Clear' }).click();
	await expect(page.getByRole('button', { name: /^Sort: Title/ })).toBeVisible();

	// --- Rename the inner one: a name of its own, at the top -------------------------------------
	edit = await manage(page, 'Edit shelves');
	await edit.getByRole('button', { name: 'Rename Fiction / Fantasy' }).click();
	await edit.getByLabel('Name', { exact: true }).fill('Fantasy');
	await edit.getByRole('button', { name: 'Save' }).click();
	await expect(edit.getByRole('button', { name: 'Rename Fantasy' })).toBeVisible();
	expect((await folderRows(page.request)).find((f) => f.id === fantasy)?.parent_id).toBeNull();

	// --- Delete it: asked first, and the books stay -----------------------------------------------
	await edit.getByRole('button', { name: 'Delete Fantasy' }).click();
	const confirm = edit.getByRole('group', { name: 'Delete Fantasy' });
	await expect(confirm).toContainText('Its books stay in the library.');
	await confirm.getByRole('button', { name: 'Cancel' }).click();
	await expect(confirm).toHaveCount(0);
	await edit.getByRole('button', { name: 'Delete Fantasy' }).click();
	await confirm.getByRole('button', { name: 'Delete' }).click();
	await expect
		.poll(async () => (await page.request.get(`/api/v1/collections/${fantasy}`)).status())
		.toBe(404);
	await expect(edit.getByRole('button', { name: 'Rename Fantasy' })).toHaveCount(0);
	expect(await folderWorkIds(page.request, fiction)).toHaveLength(2);

	// --- A shelf with others inside: only it goes -------------------------------------------------
	const outer = await newFolder(page.request, 'Outer');
	const inner = await newFolder(page.request, 'Inner', outer);
	const innermost = await newFolder(page.request, 'Innermost', inner);
	await page.reload();
	edit = await manage(page, 'Edit shelves');
	await edit.getByRole('button', { name: 'Delete Outer', exact: true }).click();
	const asked = edit.getByRole('group', { name: 'Delete Outer', exact: true });
	await expect(asked).toContainText('stays too: Outer / Inner, Outer / Inner / Innermost.');
	await asked.getByRole('button', { name: 'Delete' }).click();
	await expect(edit.getByRole('button', { name: 'Rename Inner / Innermost' })).toBeVisible();
	const rows = await folderRows(page.request);
	expect(rows.find((f) => f.id === inner)?.parent_id).toBeNull();
	expect(rows.find((f) => f.id === innermost)?.parent_id).toBe(inner);
	expect(rows.some((f) => f.id === outer)).toBe(false);
	await page.request.delete(`/api/v1/collections/${inner}`, { headers: CSRF });
});

test('a book page: shelves to tick, genres and tags to correct', async () => {
	await page.goto(`/works/${ids.aliceWork}`);
	const shelves = page.getByRole('region', { name: 'Shelves' });
	await expect(shelves.getByRole('link', { name: 'Fiction' })).toBeVisible();
	await shelves.getByRole('button', { name: 'Add: Shelves' }).click();
	const dialog = page.getByRole('dialog', { name: /^Shelves of “/ });
	await dialog.getByLabel('New shelf').fill('For the trip');
	await dialog.getByRole('button', { name: 'Add' }).click();
	await expect(dialog.getByRole('status')).toHaveText('Added to For the trip.');
	await dialog.getByRole('checkbox', { name: 'For the trip' }).uncheck();
	await expect(dialog.getByRole('status')).toHaveText('Removed from For the trip.');
	await dialog.getByRole('button', { name: 'Close' }).click();
	await expect(shelves.getByRole('link', { name: 'For the trip' })).toHaveCount(0);

	// --- Genres and tags: correct them, filter by a tag, give them back ----------------------------
	const tag = 'E2E tag';
	await page.getByRole('button', { name: 'Edit genres and tags' }).click();
	let terms = page.getByRole('dialog', { name: 'Genres and tags' });
	await expect(terms).toContainText('This changes the book for everyone.');
	await terms.getByRole('textbox', { name: 'New tag' }).fill(tag);
	await terms.getByRole('textbox', { name: 'New tag' }).press('Enter');
	await terms.getByRole('button', { name: 'Save' }).click();
	await expect(terms).toHaveCount(0);
	const detail = async () => (await page.request.get(`/api/v1/works/${ids.aliceWork}`)).json();
	expect((await detail()).tags).toContain(tag);
	const group = page.getByRole('region', { name: 'Genres and tags' });
	const more = group.getByRole('button', { name: /more$/ });
	if (await more.count()) await more.click();
	await group.getByRole('link', { name: tag }).click();
	await expect(page).toHaveURL(/[?&]tag=E2E/);
	await expect(page.getByTestId('work-card')).toHaveCount(1);
	await expect(page.getByTestId('active-filters')).toContainText(tag);
	await page.goto(`/works/${ids.aliceWork}`);
	await page.getByRole('button', { name: 'Edit genres and tags' }).click();
	terms = page.getByRole('dialog', { name: 'Genres and tags' });
	await terms.getByRole('button', { name: 'As found' }).click();
	await expect(terms).toHaveCount(0);
	expect((await detail()).tags).not.toContain(tag);
});

test('a filter (ebook and "raven"): live count, saved, applied again', async () => {
	const kinds = ['epub', 'pdf', 'mobi', 'fb2'];
	const expected = (
		await (
			await page.request.get(
				`/api/v1/works?limit=100&filter=${encodeURIComponent(
					JSON.stringify({ all: [{ kind: kinds }, { text: 'raven' }] })
				)}`
			)
		).json()
	).total as number;
	expect(expected, 'the fixtures have a Raven ebook').toBeGreaterThan(0);
	const count = (n: number) => `${n} ${n === 1 ? 'book matches' : 'books match'} now.`;

	await page.goto('/');
	const panel = await openFilter(page);
	await panel.getByText('More conditions').click();
	await panel.locator('#fb-add').selectOption('kind');
	await panel.getByTestId('condition').getByRole('checkbox', { name: 'Ebook' }).check();
	await panel.locator('#fb-add').selectOption('text');
	await panel.locator('#fb-text-1').fill('raven');
	// The server counts what matches while the filter is being built.
	await expect(panel.getByTestId('preview')).toHaveText(count(expected));
	// A condition the server refuses is reported where it is, and nothing can be applied or saved.
	await panel.locator('#fb-add').selectOption('language');
	await panel.locator('#fb-text-2').fill('not a language code at all');
	await expect(panel.getByTestId('issue')).toBeVisible();
	await expect(panel.getByRole('button', { name: 'Apply' })).toBeDisabled();
	await panel.getByRole('button', { name: /^Remove condition 3/ }).click();
	await expect(panel.getByTestId('preview')).toHaveText(count(expected));

	// Apply: the library shows exactly those books, and the filter is in the address.
	await panel.getByRole('button', { name: 'Apply', exact: true }).click();
	await expect(page).toHaveURL(/[?&]filter=/);
	await expect(page.getByTestId('work-card')).toHaveCount(expected);
	await expect(page.getByTestId('active-filters')).toContainText('raven');

	// Save it, clear, and apply it with a tap.
	await filterMenu(await openFilter(page), 'Save this filter');
	const dialog = page.getByRole('dialog', { name: 'Save this filter' });
	await dialog.getByLabel('Name', { exact: true }).fill('Ravens in ebook');
	await dialog.getByRole('button', { name: 'Save' }).click();
	await expect(
		page.getByRole('status').filter({ hasText: 'Saved the filter “Ravens in ebook”.' })
	).toBeVisible();
	await page.getByTestId('active-filters').getByRole('button', { name: 'Clear' }).click();
	await expect(page).not.toHaveURL(/filter=/);
	await (await openFilter(page)).getByRole('button', { name: 'Ravens in ebook' }).click();
	await expect(page.getByTestId('active-filters')).toContainText('raven');
	await expect(page.getByTestId('work-card')).toHaveCount(expected);
	await page.getByTestId('active-filters').getByRole('button', { name: 'Clear' }).click();

	const edit = await manage(page, 'Edit saved filters');
	await edit.getByRole('button', { name: 'Rename Ravens in ebook' }).click();
	await edit.getByLabel('Name', { exact: true }).fill('Ravens');
	await edit.getByRole('button', { name: 'Save' }).click();
	await expect(edit.getByRole('button', { name: 'Delete Ravens' })).toBeVisible();

	// A saved filter whose shelf is gone is not applied without it.
	const shelf = await newFolder(page.request, 'Passing');
	const made = await page.request.post('/api/v1/collections', {
		headers: CSRF,
		data: { name: 'Passing filter', kind: 'smart', filter: { in_collection: shelf } }
	});
	expect(made.status(), await made.text()).toBe(201);
	const smart = ((await made.json()) as { id: number }).id;
	await page.request.delete(`/api/v1/collections/${shelf}`, { headers: CSRF });
	await page.goto('/');
	const filters = await openFilter(page);
	await filters.getByRole('button', { name: 'Passing filter' }).click();
	await expect(filters.getByRole('alert')).toHaveText(
		'A shelf in “Passing filter” is gone, so the filter was not applied.'
	);
	await expect(page).not.toHaveURL(/shelf=/);
	await page.goto(`/folders/${smart}`);
	await expect(page.getByRole('alert')).toContainText('is gone');
	await page.request.delete(`/api/v1/collections/${smart}`, { headers: CSRF });
});

test('series among the books, under the filter', async () => {
	const books = await listTitles(page.request);
	const audio = books.find((w) => w.id === ids.audioWork)!;
	const setSeries = async (id: number, series: { name: string; index: number } | null) => {
		const edited = await page.request.patch(`/api/v1/works/${id}`, {
			headers: CSRF,
			data: { series }
		});
		expect(edited.status(), await edited.text()).toBe(200);
	};
	const pair = [ids.aliceWork, audio.id];
	for (const [n, id] of pair.entries()) await setSeries(id, { name: 'E2E Saga', index: n + 1 });

	// Two books of a series are one card; the count is still of books.
	await page.goto('/');
	const cards = page.getByTestId('work-card');
	const series = page.getByTestId('series-card').filter({ hasText: 'E2E Saga' });
	await expect(series).toContainText('2 books');
	await expect(series.getByRole('link', { name: /E2E Saga Series, 2 books/ })).toBeVisible();
	await expect(cards).toHaveCount(books.length - 2);
	await expect(page.getByRole('status').filter({ hasText: /^\d+ books$/ })).toHaveText(
		`${books.length} books`
	);

	// Selecting the card selects its books, and "Select all" counts books.
	await moreAction(page, 'Select');
	const selected = page.getByRole('region', { name: 'Selection' }).getByRole('status');
	const tick = series.getByRole('checkbox', { name: 'Select E2E Saga' });
	await tick.check();
	await expect(selected).toHaveText('2 selected');
	await tick.uncheck();
	await expect(selected).toHaveText('0 selected');
	await moreAction(page, `Select all (${books.length})`);
	await expect(selected).toHaveText(`${books.length} selected`);
	await expect(tick).toBeChecked();
	await page.getByRole('button', { name: 'Done selecting' }).click();

	// A series of which one book matches is that book.
	await filterBy(page, { Audiobook: true });
	await expect(page).toHaveURL(/format=audio/);
	await expect(cards.filter({ hasText: audio.title })).toHaveCount(1);
	await expect(series).toHaveCount(0);
	await filterBy(page, { Ebook: true });
	await expect(series).toContainText('2 of 2 match');
	// The name of the series finds it, and the card carries the filter to its page.
	await page.getByRole('searchbox').fill('Saga');
	await expect(page).toHaveURL(/q=Saga/);
	await expect(cards).toHaveCount(0);
	await series.getByRole('link').click();
	await expect(page.getByTestId('applied-chips')).toContainText('Audiobook');
	await expect(page.getByRole('heading', { name: 'E2E Saga', level: 1 })).toBeVisible();
	await page.goBack();
	await expect(series).toBeVisible();
	await page.getByTestId('active-filters').getByRole('button', { name: 'Clear' }).click();

	// Old addresses of the Series view open Books.
	await page.goto('/?view=series&sort=name&q=Saga');
	await expect(page).toHaveURL(/\/\?q=Saga&sort=title$/);
	await expect(series).toBeVisible();
	await page.goto('/series');
	await expect(page).toHaveURL(/\/$/);
	await expect(series).toBeVisible();

	// The old address of the Folders view is the Library.
	await page.goto('/?view=folders');
	await expect(page).toHaveURL(/\/$/);
	await expect(page.getByTestId('work-card')).toHaveCount(books.length - 2);
	// Later tests count one card per book.
	for (const id of pair) await setSeries(id, null);
	await page.reload();
	await expect(page.getByTestId('work-card')).toHaveCount(books.length);
});

test('a default filter: applied after a reload and in a new session, cleared, back to it', async ({
	browser
}) => {
	const books = await listTitles(page.request);
	await page.goto('/');
	const dialog = await openFilter(page);
	await dialog.getByRole('checkbox', { name: 'Ebook', exact: true }).check();
	await filterMenu(dialog, 'Make default');
	const line = page.getByTestId('active-filters');
	await expect(line).toContainText('Ebook');
	await expect
		.poll(
			async () =>
				(await (await page.request.get('/api/v1/me/settings')).json()).library_filter?.formats
		)
		.toEqual(['epub', 'pdf', 'mobi', 'fb2']);
	const cards = page.getByTestId('work-card');
	// From the server: the list on screen may still be loading.
	const ebooks = JSON.stringify({ kind: ['epub', 'pdf', 'mobi', 'fb2'] });
	const found = await page.request.get(
		`/api/v1/works?limit=1&filter=${encodeURIComponent(ebooks)}`
	);
	const epubs = ((await found.json()) as { total: number }).total;
	expect(epubs).toBeGreaterThan(0);
	expect(epubs).toBeLessThan(books.length);
	await expect(cards).toHaveCount(epubs);
	await page.reload();
	await expect(line).toContainText('Ebook');
	await expect(cards).toHaveCount(epubs);

	const other = await browser.newContext({ baseURL });
	const second = await other.newPage();
	const seen = watchErrors(second);
	await logIn(second);
	await expect(second.getByTestId('active-filters')).toContainText('Ebook');
	await expect(second.getByTestId('work-card')).toHaveCount(epubs);
	expect(seen, seen.join('\n')).toEqual([]);
	await other.close();

	await line.getByRole('button', { name: 'Clear' }).click();
	await expect(cards).toHaveCount(books.length);
	await page.reload();
	await expect(cards).toHaveCount(books.length);
	await line.getByRole('button', { name: 'Back to default' }).click();
	await expect(cards).toHaveCount(epubs);

	// No default any more.
	const again = await openFilter(page);
	await again.getByRole('button', { name: 'Clear', exact: true }).click();
	await filterMenu(again, 'Make default');
	await expect(cards).toHaveCount(books.length);
	await page.goto('/');
	await expect(cards).toHaveCount(books.length);
	await expect(line).toHaveCount(0);
});

test('the sort: reversed, made the default, changed in the settings', async ({ browser }) => {
	const titles = (on: Page) => on.getByTestId('work-card').locator('.title').allTextContents();
	const sortBy = async (on: Page, entry: RegExp) => {
		await on.getByRole('button', { name: /^Sort: / }).click();
		await on.getByRole('menu').getByRole('menuitemradio', { name: entry }).click();
	};
	const books = await listTitles(page.request);
	await page.goto('/');
	await expect(page.getByTestId('work-card')).toHaveCount(books.length);
	const byTitle = await titles(page);
	// By author is the server's order (by surname), with the names shown as they are.
	const answer = await page.request.get('/api/v1/works?sort=author&limit=100');
	const filed = (await answer.json()).items as { title: string; author_sort?: string | null }[];
	// (a surname first: "Poe, Edgar Allan" for Edgar Allan Poe)
	expect(filed.some((w) => w.author_sort?.startsWith('Poe,'))).toBe(true);
	await sortBy(page, /^Author/);
	await expect(page).toHaveURL(/sort=author/);
	await expect.poll(() => titles(page)).toEqual(filed.map((w) => w.title));
	await expect(
		page.getByTestId('work-card').filter({ hasText: 'Edgar Allan Poe' }).first()
	).toBeVisible();
	await sortBy(page, /^Title/);
	await expect.poll(() => titles(page)).toEqual(byTitle);
	// Choosing the one already on reverses it.
	await sortBy(page, /^Title/);
	await expect(page).toHaveURL(/sort=-title/);
	await expect.poll(() => titles(page)).toEqual([...byTitle].reverse());
	await expect(page.getByRole('button', { name: 'Sort: Title, Z to A' })).toBeVisible();

	await page.getByRole('button', { name: /^Sort: / }).click();
	await page.getByRole('menuitem', { name: 'Use as default' }).click();
	await expect
		.poll(
			async () =>
				(await (await page.request.get('/api/v1/me/settings')).json()).library_sort as string
		)
		.toBe('-title');
	await page.goto('/');
	await expect.poll(() => titles(page)).toEqual([...byTitle].reverse());

	const other = await browser.newContext({ baseURL });
	const second = await other.newPage();
	const seen = watchErrors(second);
	await logIn(second);
	await expect.poll(() => titles(second)).toEqual([...byTitle].reverse());
	// The address wins over the default.
	await second.goto('/?sort=title');
	await expect.poll(() => titles(second)).toEqual(byTitle);
	expect(seen, seen.join('\n')).toEqual([]);
	await other.close();

	// The settings show both defaults, and change them.
	await page.goto('/settings');
	const sorting = page.getByLabel('Default sorting');
	await expect(sorting).toHaveValue('-title');
	await sorting.selectOption('title');
	const filter = page.getByTestId('default-filter');
	await expect(filter).toContainText('None');
	await page.getByRole('button', { name: 'Change…' }).click();
	const dialog = page.getByRole('dialog', { name: 'Filters' });
	await dialog.getByRole('checkbox', { name: 'Ebook', exact: true }).check();
	await dialog.getByRole('button', { name: 'Make default' }).click();
	await expect(filter).toContainText('Ebook');
	await page
		.getByRole('region', { name: 'Library' })
		.getByRole('button', { name: 'Remove', exact: true })
		.click();
	await expect(filter).toContainText('None');
	await expect
		.poll(async () => {
			const saved = await (await page.request.get('/api/v1/me/settings')).json();
			return [saved.library_sort, saved.library_filter ?? null];
		})
		.toEqual(['title', null]);
	await page.goto('/');
	await expect.poll(() => titles(page)).toEqual(byTitle);
});

test('a clipping brings a book without a read into the Journal', async () => {
	const books = await listTitles(page.request);
	let unread: WorkTitle | undefined;
	let item = 0;
	for (const book of books) {
		const reads = await (await page.request.get(`/api/v1/works/${book.id}/reads`)).json();
		const detail = await (await page.request.get(`/api/v1/works/${book.id}`)).json();
		const epub = (detail.items as WorkItem[]).find((i) => i.kind === 'epub');
		if ((reads as unknown[]).length === 0 && epub && book.id !== ids.aliceWork) {
			unread = book;
			item = epub.id;
			break;
		}
	}
	expect(unread, 'a book nobody has read').toBeTruthy();
	const clip = await newClipping(page, item, {
		kind: 'quote',
		locator: {
			href: '',
			locations: { totalProgression: 0.3 },
			text: { highlight: 'Kept from a book never read' }
		}
	});

	// A link to a book no loaded row has (here: another year) still shows its card.
	await page.goto(`/journal?book=${unread!.id}&year=2020`);
	await expect(page.locator(`#book-${unread!.id}`)).toContainText('1 clipping');

	await page.goto('/journal');
	const card = page.getByTestId('journal-entry').filter({ hasText: unread!.title });
	await expect(card).toContainText('1 clipping');
	await card.getByRole('link', { name: /1 clipping/ }).click();
	await expect(page).toHaveURL(new RegExp(`/journal/works/${unread!.id}/clippings`));
	// A note being written survives another kind filter and a look at the book.
	const clipping = page.getByTestId('clipping');
	await clipping.getByRole('button', { name: 'Clipping actions' }).click();
	await page.getByRole('menuitem', { name: 'Edit note' }).click();
	await clipping.getByRole('textbox').fill('half a note');
	await page.getByLabel('Kind').selectOption('moment');
	await expect(clipping).toHaveCount(0);
	await page.getByLabel('Kind').selectOption('');
	await expect(clipping.getByRole('textbox')).toHaveValue('half a note');
	await clipping.getByRole('button', { name: 'Open in book' }).click();
	await expect(page.getByTestId('visit-banner')).toBeVisible();
	await page.goBack();
	await expect(clipping.getByRole('textbox')).toHaveValue('half a note');
	await clipping.getByRole('button', { name: 'Cancel' }).click();
	await page.getByRole('button', { name: /Kept from a book never read/ }).click();
	await expect(page).toHaveURL(new RegExp(`/read/${item}\\?clipping=${clip}`));
	await expect(page.getByTestId('visit-banner')).toBeVisible();
	const removed = await page.request.delete(`/api/v1/clippings/${clip}`, { headers: CSRF });
	expect(removed.status()).toBe(204);
});

test('the next person to sign in on the same browser gets none of my filters', async ({
	browser
}) => {
	const admin = await browser.newContext({ baseURL });
	const manage = await admin.newPage();
	await logIn(manage);
	const name = 'e2e-next';
	const secret = 'e2e-next-password-1';
	const made = await manage.request.post('/api/v1/users', {
		headers: CSRF,
		data: { username: name, password: secret }
	});
	expect(made.status(), await made.text()).toBe(201);
	const id = (await made.json()).id as number;

	const shared = await browser.newContext({ baseURL });
	const on = await shared.newPage();
	// The requests of the ended session fail with 401, which Chromium logs.
	const seen = watchErrors(on, (text) => /status of 401/.test(text));
	await logIn(on);
	await filterBy(on, { Ebook: true });
	await expect(on).toHaveURL(/format=ebook/);
	// The session ends under the page: the way back keeps no filter.
	await shared.clearCookies();
	await on.getByRole('searchbox').fill('a');
	await expect(on).toHaveURL(/\/login/);
	expect(decodeURIComponent(on.url())).not.toContain('format=');
	await on.getByLabel('Username').fill(name);
	await on.getByLabel('Password').fill(secret);
	await on.getByRole('button', { name: 'Log in' }).click();
	await skipSetup(on);
	await expect(on.getByTestId('active-filters')).toHaveCount(0);
	await expect(on).not.toHaveURL(/format=/);
	expect(seen, seen.join('\n')).toEqual([]);
	await shared.close();
	expect((await manage.request.delete(`/api/v1/users/${id}`, { headers: CSRF })).ok()).toBe(true);
	await admin.close();
});

test('a comic: bookmark a page, see it in the list, keep it after a reload, remove it', async () => {
	// The comic is in a folder of its own: add it as a library and wait for the scan.
	const created = await page.request.post('/api/v1/libraries', {
		headers: CSRF,
		data: { name: 'Comics', root: process.env.E2E_COMICS_LIBRARY ?? '' }
	});
	expect(created.status(), await created.text()).toBe(201);
	const comicsLibrary = (await created.json()).id as number;
	const scan = await page.request.post(`/api/v1/libraries/${comicsLibrary}/scan`, {
		headers: CSRF
	});
	expect(scan.status()).toBe(202);
	await expect
		.poll(
			async () =>
				(await (await page.request.get('/api/v1/works?kind=comic')).json()).total as number,
			{ timeout: 60_000 }
		)
		.toBe(1);
	const [found] = (await (await page.request.get('/api/v1/works?kind=comic')).json())
		.items as WorkTitle[];
	const detail = await (await page.request.get(`/api/v1/works/${found.id}`)).json();
	const item = (detail.items as WorkItem[]).find((i) => i.kind === 'comic');
	expect(item, 'the comic has a comic item').toBeTruthy();
	comic = { work: found.id, item: item!.id, title: found.title };

	await page.goto(`/read/${comic!.item}`);
	const reader = page.getByTestId('comic-reader');
	await expect(reader).toBeVisible();
	const toggle = page.getByTestId('bookmark-toggle');
	await expect(toggle).toBeEnabled({ timeout: 30_000 });
	await expect(page.getByRole('alert')).toHaveCount(0);
	await expect(toggle).toHaveAttribute('aria-pressed', 'false');

	await toggle.click();
	await expect(toggle).toHaveAttribute('aria-pressed', 'true');
	const marks = async () =>
		(await (await page.request.get(`/api/v1/items/${comic!.item}/bookmarks`)).json()) as {
			id: string;
			page: number;
		}[];
	await expect.poll(async () => (await marks()).map((m) => m.page)).toEqual([1]);

	// The list of bookmarks names the page; a note is saved with it.
	await page.getByRole('button', { name: /^Bookmarks/ }).click();
	const panel = page.getByTestId('bookmarks-panel');
	await expect(panel.getByRole('button', { name: 'Page 1', exact: true })).toBeVisible();
	await panel.getByLabel('Note for page 1').fill('first panel');
	await panel.getByLabel('Note for page 1').blur();
	await expect
		.poll(
			async () =>
				(await (await page.request.get(`/api/v1/items/${comic!.item}/bookmarks`)).json())[0]?.note
		)
		.toBe('first panel');

	// It is still there after a reload (it comes from the server), and the button remembers it.
	await page.reload();
	await expect(page.getByTestId('bookmark-toggle')).toBeEnabled({ timeout: 30_000 });
	await expect(page.getByTestId('bookmark-toggle')).toHaveAttribute('aria-pressed', 'true');
	await expect(page.getByRole('button', { name: 'Bookmarks (1)' })).toBeVisible();

	// On a phone every button of the bar is on the screen, and Escape closes the settings from a switch.
	const size = page.viewportSize();
	await page.setViewportSize({ width: 360, height: 740 });
	const settings = page.getByRole('button', { name: 'Settings', exact: true });
	const box = await settings.boundingBox();
	expect(box!.x + box!.width).toBeLessThanOrEqual(360);
	await settings.click();
	const grey = page.getByLabel('Shades of grey');
	await grey.check();
	await grey.uncheck();
	await grey.press('Escape');
	await expect(grey).toHaveCount(0);
	if (size) await page.setViewportSize(size);

	// Pressing the button again removes it.
	await page.getByTestId('bookmark-toggle').click();
	await expect(page.getByTestId('bookmark-toggle')).toHaveAttribute('aria-pressed', 'false');
	await expect.poll(async () => (await marks()).length).toBe(0);
});

test('a part of a comic page saved as a clipping is outlined when opened', async () => {
	await page.goto(`/read/${comic!.item}`);
	await expect(page.getByTestId('comic-reader')).toBeVisible();
	const save = page.getByRole('button', { name: 'Save a clipping' });
	await expect(save).toBeEnabled();
	await save.click();
	await page
		.getByRole('menuitem', { name: /^Save region/ })
		.first()
		.click();
	const dialog = page.getByRole('dialog', { name: /^Clip: Page/ });
	await expect
		.poll(() => dialog.locator('img').evaluate((i: HTMLImageElement) => i.naturalWidth))
		.toBeGreaterThan(0);
	// The arrows with Shift shrink the frame from the whole page.
	const frame = dialog.getByRole('application');
	await frame.focus();
	for (let i = 0; i < 10; i += 1) await page.keyboard.press('Shift+ArrowUp');

	// Escape does not throw a typed note away without asking.
	await dialog.getByRole('textbox', { name: 'Note' }).fill('the best panel');
	await page.keyboard.press('Escape');
	const ask = dialog.getByRole('group', { name: 'Discard your note?' });
	await ask.getByRole('button', { name: 'Keep writing' }).click();
	await page.keyboard.press('Escape');
	await page.keyboard.press('Escape');
	await expect(dialog).toBeVisible();
	await expect(dialog.getByRole('textbox', { name: 'Note' })).toHaveValue('the best panel');

	// A save that fails says so inside the dialog.
	const clippings = `**/api/v1/items/${comic!.item}/clippings`;
	await page.route(clippings, (route) =>
		route.fulfill({ status: 500, json: { error: 'internal', message: 'no' } })
	);
	await dialog.getByRole('button', { name: 'Save region' }).click();
	await expect(dialog.getByRole('alert')).toContainText('Something went wrong');
	await page.unroute(clippings);
	expect(problems.splice(0).filter((p) => !p.includes('status of 500'))).toEqual([]);
	await dialog.getByRole('button', { name: 'Save region' }).click();
	await expect(page.getByTestId('clip-toast')).toContainText('Saved to your Journal');

	await page.goto(`/journal/works/${comic!.work}/clippings?kind=region`);
	const card = page.getByTestId('clipping');
	await expect(card).toHaveCount(1);
	await card.getByRole('button', { name: /^Open in the reader/ }).click();
	await expect(page).toHaveURL(new RegExp(`/read/${comic!.item}\\?clipping=`));
	await expect(page.getByTestId('clip-region')).toBeVisible();
	await page.goBack();
	await expect(page).toHaveURL(/\/journal\/works\/\d+\/clippings\?.*clipping=[0-9a-f-]+/);

	// The note editor stays open, with its text, until the change is stored.
	await card.getByRole('button', { name: 'Clipping actions' }).click();
	await page.getByRole('menuitem', { name: 'Edit note' }).click();
	const note = card.getByRole('textbox');
	await expect(note).toHaveValue('the best panel');
	await note.fill('the very best panel');
	await page.route('**/api/v1/clippings/*', (route) =>
		route.request().method() === 'PATCH'
			? route.fulfill({ status: 500, json: { error: 'internal', message: 'no' } })
			: route.continue()
	);
	await card.getByRole('button', { name: 'Save' }).click();
	await expect(card.getByRole('alert')).toContainText('Something went wrong');
	await expect(note).toHaveValue('the very best panel');
	await page.unroute('**/api/v1/clippings/*');
	expect(problems.splice(0).filter((p) => !p.includes('status of 500'))).toEqual([]);
	await card.getByRole('button', { name: 'Save' }).click();
	await expect(note).toHaveCount(0);
	await expect(card).toContainText('the very best panel');
});

test('visiting a clipping does not move the saved position: PDF and comic', async () => {
	const banner = page.getByTestId('visit-banner');
	const cases = [
		{
			item: ids.pdfItem,
			reader: 'pdf-reader',
			saved: { locator: { href: 'pdf', locations: { position: 3 } }, percent: 90 }
		},
		{
			item: comic!.item,
			reader: 'comic-reader',
			saved: { locator: { type: 'comic', page: 4, pages: 4 }, percent: 90 }
		}
	];
	for (const at of cases) {
		const clip = await newClipping(page, at.item, { kind: 'page', page_index: 0 });
		const saved = await setProgress(page, at.item, at.saved);
		await page.goto(`/read/${at.item}?clipping=${clip}`);
		await expect(page.getByTestId(at.reader)).toBeVisible();
		await expect(banner).toBeVisible();
		await page.waitForTimeout(1000);
		await rotate(page);
		await page.waitForTimeout(SAVE_WAIT_MS);
		await page.goto('/journal');
		await page.waitForTimeout(500);
		expect(await progressOf(page, at.item), at.reader).toEqual(saved);

		// A page turn ends the visit.
		await page.goto(`/read/${at.item}?clipping=${clip}`);
		await expect(banner).toBeVisible();
		await page.waitForTimeout(1500);
		// "Next" whatever the reading direction.
		await page.keyboard.press('PageDown');
		await expect(banner).toHaveCount(0);
		await expect
			.poll(async () => (await progressOf(page, at.item))?.percent)
			.not.toBe(at.saved.percent);
	}
});

test('a moment plays without moving the saved position, until "Continue from here"', async () => {
	const moment = await newClipping(page, ids.audioItem, {
		kind: 'moment',
		position_s: 200,
		span_s: 3
	});
	const saved = await setProgress(page, ids.audioItem, {
		locator: { type: 'audio', position_s: 60 },
		percent: 5,
		position_s: 60
	});
	const clock = () =>
		page.evaluate(
			() => (window as unknown as { __media?: HTMLMediaElement }).__media?.paused ?? null
		);
	await page.goto(`/journal/clippings/${moment}`);
	const card = page.locator(`#clip-${moment}`);
	await card.getByRole('button', { name: /Play this moment/ }).click();
	const player = page.getByTestId('mini-player');
	const banner = player.getByTestId('visit-banner');
	await expect(banner).toBeVisible();
	// It plays, and stops at the end of the span.
	await expect.poll(clock, { timeout: 20_000 }).toBe(false);
	await expect.poll(clock, { timeout: 20_000 }).toBe(true);
	await player.getByRole('button', { name: 'Close player' }).click();
	await page.waitForTimeout(500);
	expect(await progressOf(page, ids.audioItem)).toEqual(saved);

	// Play after the moment is over is "Continue from here".
	await card.getByRole('button', { name: /Play this moment/ }).click();
	await expect.poll(clock, { timeout: 20_000 }).toBe(false);
	await expect.poll(clock, { timeout: 20_000 }).toBe(true);
	await player.getByRole('button', { name: 'Play', exact: true }).click();
	await expect(banner).toHaveCount(0);
	await expect
		.poll(async () => (await progressOf(page, ids.audioItem))?.position_s ?? 0, { timeout: 20_000 })
		.toBeGreaterThanOrEqual(200);
	await player.getByRole('button', { name: 'Close player' }).click();
});

test('admin: a second user limited to one library and to "Teen" sees only what is allowed', async ({
	browser
}) => {
	test.setTimeout(120_000);
	const kid = { name: 'young-reader', password: 'e2e-young-reader-pass' };
	const bookCount = (await listTitles(page.request)).filter((w) => w.id !== comic!.work).length;
	const libraries = (await (await page.request.get('/api/v1/libraries')).json()) as {
		id: number;
		name: string;
	}[];
	const books = libraries.find((l) => l.name === 'Books')!;

	// --- Admin: create the user and open its access panel ---------------------------------------
	await page.goto('/admin');
	const users = page.getByRole('region', { name: 'Users' });
	await users.getByLabel('Username').fill(kid.name);
	await users.getByLabel('Password').fill(kid.password);
	await users.getByRole('button', { name: 'Add user' }).click();
	const row = users.getByRole('listitem').filter({ hasText: kid.name });
	await expect(row).toBeVisible();
	await row.getByRole('button', { name: `Access of ${kid.name}` }).click();
	const access = row.getByTestId('user-access');
	await access.getByLabel('Only these:').check();
	await access.getByRole('checkbox', { name: 'Books', exact: true }).check();
	// The first limit turns "books without an age rating" off, unless the admin ticks it.
	const unrated = access.getByLabel('Allow books without an age rating');
	await expect(unrated).toBeDisabled();
	// The choices are the server's names, the canonical ones.
	const info = await (await page.request.get('/api/v1/info')).json();
	expect(info.age_ratings).toContain('Teen');
	await expect(access.getByLabel('Highest age rating').locator('option')).toHaveText([
		'No limit',
		...(info.age_ratings as string[])
	]);
	await access.getByLabel('Highest age rating').selectOption('Teen');
	await expect(unrated).toBeEnabled();
	await expect(unrated).not.toBeChecked();
	await expect(
		access.getByText('Books without an age rating are hidden from this user too.')
	).toBeVisible();
	await access.getByRole('button', { name: 'Save access' }).click();
	await expect(access.getByRole('status')).toContainText('Saved');
	await expect(row.getByTestId('access-summary')).toHaveText(
		'1 of 2 libraries · up to Teen, no unrated'.replace('2', String(libraries.length))
	);

	// --- The user, in a browser of their own ----------------------------------------------------
	const other = await browser.newContext({ baseURL });
	try {
		const forbidden = `/api/v1/works/${comic!.work}`;
		const kidPage = await other.newPage();
		// The page asks for a book the user may not see: the 404 is what this step is about.
		const kidProblems = watchErrors(
			kidPage,
			(text, url) => /status of 404/.test(text) && new URL(url).pathname === forbidden
		);
		await logIn(kidPage, kid.name, kid.password);
		// With the default (no unrated books) the fixtures, which have no age rating, are all hidden.
		await expect(kidPage.getByTestId('empty')).toBeVisible();
		await expect(kidPage.getByTestId('work-card')).toHaveCount(0);

		// The admin allows unrated books: the user then sees every book of "Books", and no comic.
		await unrated.check();
		await access.getByRole('button', { name: 'Save access' }).click();
		await expect(access.getByRole('status')).toContainText('Saved');
		await expect(row.getByTestId('access-summary')).toContainText('up to Teen');
		await expect(row.getByTestId('access-summary')).not.toContainText('no unrated');
		await kidPage.reload();
		await expect(kidPage.getByTestId('work-card')).toHaveCount(bookCount);

		// The book page of an ordinary user: the same buttons, and a gear without an admin section.
		await kidPage.goto(`/works/${ids.aliceWork}`);
		await expect(kidPage.getByRole('link', { name: /^(Read|Continue at)/ })).toBeVisible();
		const downloads = await openMenu(kidPage, 'Download');
		await expect(downloads.getByRole('menuitem').first()).toContainText(/[KM]B/);
		await kidPage.keyboard.press('Escape');
		const statuses = await openMenu(kidPage, 'Status');
		await expect(statuses.getByRole('menuitemradio')).toHaveCount(4);
		await kidPage.keyboard.press('Escape');
		const gear = await openMenu(kidPage, 'Book menu');
		await expect(gear.getByRole('menuitem')).toHaveText([
			'Hide from my library',
			'Write a review…',
			'Notes and highlights…',
			'File details…',
			// Every user may identify unless the admin says otherwise (ADR 0022).
			'Identify…'
		]);
		await expect(gear.getByText('Admin')).toHaveCount(0);
		await kidPage.keyboard.press('Escape');
		await kidPage.goto('/');
		await expect(kidPage.getByText(comic!.title)).toHaveCount(0);
		// One library only: no library filter, and the libraries they may use are one.
		await expect(kidPage.getByLabel('Location', { exact: true })).toHaveCount(0);
		const mine = await (await kidPage.request.get('/api/v1/libraries/summary')).json();
		expect((mine as { id: number }[]).map((l) => l.id)).toEqual([books.id]);

		// The comic from the other library does not exist for them: the page says so, the API answers
		// 404 (not 403, so its existence does not leak), also for its cover and its pages.
		await kidPage.goto(`/works/${comic!.work}`);
		await expect(kidPage.getByRole('heading', { name: 'Book not found' })).toBeVisible();
		for (const path of [
			forbidden,
			`/api/v1/works/${comic!.work}/cover`,
			`/api/v1/items/${comic!.item}/pages`,
			`/api/v1/items/${comic!.item}/bookmarks`
		]) {
			expect((await kidPage.request.get(path)).status(), path).toBe(404);
		}
		// A search finds it for the admin (so the query is a good one) and not for them.
		const query = '/api/v1/works?q=comic&limit=100';
		expect(((await (await page.request.get(query)).json()) as { total: number }).total).toBe(1);
		expect(((await (await kidPage.request.get(query)).json()) as { total: number }).total).toBe(0);
		expect(kidProblems.splice(0), 'no console errors besides the expected 404').toEqual([]);
		await kidPage.close();
	} finally {
		await other.close();
	}
	// The admin still sees the comic.
	expect((await page.request.get(`/api/v1/works/${comic!.work}`)).status()).toBe(200);
});

test('without SMTP the send-to-e-reader button is not offered', async () => {
	const info = await (await page.request.get('/api/v1/info')).json();
	expect(info.features.send_to_ereader).toBe(false);
	await page.goto(`/works/${ids.aliceWork}`);
	await expect(page.getByRole('link', { name: /^(Read|Continue at)/ })).toBeVisible();
	const downloads = await openMenu(page, 'Download');
	await expect(downloads.getByRole('menuitem').first()).toBeVisible();
	await expect(downloads.getByRole('menuitem', { name: /e-reader/i })).toHaveCount(0);
	// And the route itself is off.
	const files = await (await page.request.get(`/api/v1/items/${ids.aliceItem}/files`)).json();
	const sent = await page.request.post(`/api/v1/files/${files[0].id}/send`, {
		headers: CSRF,
		data: { ereader_id: 1 }
	});
	expect(sent.status()).toBe(404);
	expect((await sent.json()).error).toBe('send_disabled');
});

test('the book page: every action is reachable from its buttons and its gear', async () => {
	test.setTimeout(150_000);
	// Nothing leaves the machine: the providers' answers are made up here.
	await page.route('**/api/v1/works/*/candidates*', (route) =>
		route.fulfill({
			json: {
				errors: [],
				candidates: [
					{
						provider: 'openlibrary',
						external_id: 'OL1W',
						score: 0.6,
						title: 'A made-up candidate',
						authors: ['Somebody'],
						narrators: [],
						cover_url: null
					}
				]
			}
		})
	);
	await page.route('**/api/v1/works/*/match', (route) =>
		route.request().method() === 'POST'
			? route.fulfill({ json: { result: 'no_providers', message: null, work: {} } })
			: route.fallback()
	);

	const title = await titleOf(page.request, ids.aliceWork);
	await page.goto(`/works/${ids.aliceWork}`);
	const actions = page.getByTestId('book-actions');
	const gear = async (entry: string) => {
		const menu = await openMenu(page, 'Book menu');
		await menu.getByRole('menuitem', { name: entry }).click();
	};
	const close = async (name: string | RegExp) => {
		const dialog = page.getByRole('dialog', { name });
		await dialog.getByRole('button', { name: 'Close', exact: true }).click();
		await expect(dialog).toHaveCount(0);
	};

	// --- Download: every file, with its size ---
	const downloads = await openMenu(page, 'Download');
	await expect(downloads.getByRole('menuitem').first()).toContainText(/[KM]B/);
	await expect(downloads.getByRole('menuitem').first()).toHaveAttribute(
		'href',
		/\/api\/v1\/files\/\d+\/content\?download=1/
	);
	// Picking one saves the file and stays on the page.
	const saved = page.waitForEvent('download');
	await downloads.getByRole('menuitem').first().click();
	expect((await saved).suggestedFilename()).toMatch(/\.epub$/);
	await expect(page).toHaveURL(new RegExp(`/works/${ids.aliceWork}$`));

	// The gear is in the top right corner of the page's content, on a phone above everything else.
	const wheel = page.getByTestId('book-gear').getByRole('button', { name: 'Book menu' });
	const size = page.viewportSize()!;
	for (const viewport of [size, { width: 390, height: 844 }]) {
		await page.setViewportSize(viewport);
		const at = (await wheel.boundingBox())!;
		const title = (await page.getByRole('heading', { level: 1 }).boundingBox())!;
		const content = (await page.locator('article').boundingBox())!;
		expect(Math.abs(at.x + at.width - (content.x + content.width))).toBeLessThan(2);
		expect(at.y).toBeLessThan(title.y + title.height);
		if (viewport.width < 500) {
			const cover = (await page.locator('article > .cover').boundingBox())!;
			expect(at.y + at.height).toBeLessThanOrEqual(cover.y);
		}
	}
	await page.setViewportSize(size);

	// --- the gear of an admin ---
	const menu = await openMenu(page, 'Book menu');
	await expect(menu.getByRole('menuitem')).toHaveText([
		'Hide from my library',
		'Edit review…',
		'Notes and highlights…',
		'File details…',
		'Identify…',
		'Edit details…',
		'Merge into…',
		'Match again'
	]);
	await page.keyboard.press('Escape');

	const shelves = page.getByRole('region', { name: 'Shelves' });
	await shelves.getByRole('button', { name: 'Add: Shelves' }).click();
	const ticks = page.getByRole('dialog', { name: `Shelves of “${title}”` });
	await expect(ticks.getByRole('checkbox', { name: 'Fiction' })).toBeChecked();
	await ticks.getByRole('checkbox', { name: 'Archive' }).check();
	await expect(ticks.getByRole('status')).toHaveText('Added to Archive.');
	await ticks.getByRole('checkbox', { name: 'Archive' }).uncheck();
	await expect(ticks.getByRole('status')).toHaveText('Removed from Archive.');
	await close(`Shelves of “${title}”`);

	await gear('Hide from my library');
	await expect(page.getByTestId('hidden-badge')).toBeVisible();
	await gear('Unhide');
	await expect(page.getByTestId('hidden-badge')).toHaveCount(0);

	await gear('Edit review…');
	await expect(page).toHaveURL(/\/journal\?read=\d+&edit=1/);
	const editor = page.getByRole('form', { name: `Your review of ${title}` });
	await expect(editor.getByRole('textbox')).toHaveValue('A fine book about a rabbit hole.');
	await editor.getByRole('button', { name: 'Cancel' }).click();
	await expect(page).not.toHaveURL(/edit=1/);
	await page.goBack();
	await expect(page).toHaveURL(new RegExp(`/works/${ids.aliceWork}$`));

	// A bookmark (where the reader left off), then its list, export and "open".
	const at = (await progressOf(page, ids.aliceItem))!.locator;
	const made = await page.request.post(`/api/v1/items/${ids.aliceItem}/annotations`, {
		headers: CSRF,
		data: { kind: 'bookmark', locator: at }
	});
	expect(made.status(), await made.text()).toBe(201);
	await gear('Notes and highlights…');
	const notes = page.getByRole('dialog', { name: 'Notes and highlights' });
	const link = notes.getByRole('link', { name: 'Export Markdown' });
	await expect(link).toBeVisible();
	expect((await page.request.get((await link.getAttribute('href'))!)).status()).toBe(200);
	await close('Notes and highlights');

	await gear('File details…');
	await expect(page.getByRole('dialog', { name: 'File details' })).toContainText('.epub');
	await close('File details');

	// --- reading history ---
	const status = await openMenu(page, 'Finished');
	await status.getByRole('menuitem', { name: 'Reading history…' }).click();
	const history = page.getByRole('dialog', { name: 'Reading history' });
	await history.getByRole('button', { name: 'Add a past read…' }).click();
	await history.locator('input[type=date]').last().fill('2020-02-02');
	await history.getByRole('button', { name: 'Add read' }).click();
	const reads = history.getByRole('list', { name: 'Your reads of this book' });
	await expect(reads.getByRole('listitem')).toHaveCount(2);
	await reads
		.getByRole('listitem')
		.last()
		.getByRole('button', { name: /^Delete/ })
		.click();
	await expect(reads.getByRole('listitem')).toHaveCount(1);
	await close('Reading history');

	// --- what the Inbox did, for this book ---
	await gear('Identify…');
	const identify = page.getByRole('dialog', { name: `Identify “${title}”` });
	await expect(identify.getByTestId('candidate')).toContainText('A made-up candidate');
	await identify.getByRole('button', { name: 'Try again' }).click();
	await expect(identify.getByRole('status')).toContainText('No metadata provider');
	await identify.getByRole('button', { name: 'No match' }).click();
	await expect(identify).toHaveCount(0);
	const detail = async () => (await page.request.get(`/api/v1/works/${ids.aliceWork}`)).json();
	await expect.poll(async () => (await detail()).match_state).toBe('no_match');

	await gear('Match again');
	await expect(page.getByRole('status').filter({ hasText: 'No metadata provider' })).toBeVisible();

	await gear('Edit details…');
	const edit = page.getByRole('dialog', { name: 'Edit details' });
	await expect(edit.getByLabel(/^Title/)).toHaveValue(title);
	await expect(edit.getByLabel(/^Cover image/)).toBeVisible();
	await edit.getByRole('button', { name: 'Cancel' }).click();

	// --- merge the PDF into this book, pick it from the Read menu, split it off again ---
	await gear('Merge into…');
	const merge = page.getByRole('dialog', { name: 'Merge into…' });
	await merge.getByLabel('Search the library').fill('Tiny');
	await merge.getByRole('button', { name: 'Search' }).click();
	await merge.getByRole('radio', { name: /Tiny Test PDF/ }).check();
	await expect(merge.getByRole('button', { name: /^Merge this book into/ })).toBeVisible();
	await merge.getByRole('button', { name: /into this book$/ }).click();
	await expect(merge).toHaveCount(0);
	const formats = await openMenu(page, 'Choose a format');
	await expect(formats.getByRole('menuitem')).toHaveText([/^EPUB/, /^PDF/, /^Just look/]);
	// A format of the list opens its reader.
	await formats.getByRole('menuitem', { name: /^PDF/ }).click();
	await expect(page).toHaveURL(new RegExp(`/read/${ids.pdfItem}$`));
	await expect(page.getByTestId('pdf-reader')).toBeVisible();
	await expect(page.getByText('Opening the PDF…')).toBeHidden({ timeout: 30_000 });
	await page.goto(`/works/${ids.aliceWork}`);
	await gear('Split format…');
	const split = page.getByRole('dialog', { name: 'Split a format into its own book' });
	await split.getByRole('radio', { name: /PDF/ }).check();
	await split.getByRole('button', { name: 'Split into its own book' }).click();
	await expect(page.getByRole('status').filter({ hasText: 'Moved to its own book' })).toBeVisible();
	await expect(actions.getByRole('button', { name: 'Choose a format' })).toHaveCount(0);

	// --- the highlight opens the reader at its place ---
	await gear('Notes and highlights…');
	await page
		.getByRole('dialog', { name: 'Notes and highlights' })
		.getByTestId('annotations-panel')
		.locator('.head button')
		.first()
		.click();
	await expect(page).toHaveURL(new RegExp(`/read/${ids.aliceItem}\\?annotation=`));
	await expect(page.getByText('Opening the book…')).toBeHidden({ timeout: 30_000 });
	await expect(page.getByRole('alert')).toHaveCount(0);
	await page.unrouteAll({ behavior: 'wait' });
});

// Self-contained (it signs in itself), so it can run alone: `-g 'may identify'`.
test('a user may identify a book from the gear until the admin takes the permission away', async ({
	browser
}) => {
	const reader = { name: 'book-finder', password: 'e2e-book-finder-pass' };
	const adminContext = await browser.newContext({ baseURL });
	const userContext = await browser.newContext({ baseURL });
	try {
		const adminPage = await adminContext.newPage();
		const adminProblems = watchErrors(adminPage);
		await logIn(adminPage);
		const made = await adminPage.request.post('/api/v1/users', {
			headers: CSRF,
			data: { username: reader.name, password: reader.password }
		});
		expect(made.status(), await made.text()).toBe(201);
		const alice = (await listTitles(adminPage.request)).find((w) => /alice/i.test(w.title))!;

		const userPage = await userContext.newPage();
		const userProblems = watchErrors(userPage);
		// Nothing leaves the machine: the providers' answer is made up here.
		await userPage.route('**/api/v1/works/*/candidates*', (route) =>
			route.fulfill({
				json: {
					errors: [],
					candidates: [
						{
							provider: 'openlibrary',
							external_id: 'OL2W',
							score: 0.7,
							title: 'Another made-up candidate',
							authors: ['Somebody'],
							narrators: [],
							cover_url: null
						}
					]
				}
			})
		);
		await logIn(userPage, reader.name, reader.password);
		await userPage.goto(`/works/${alice.id}`);

		// --- With the permission (the default): identify, and nothing else of the admin's ----------
		let menu = await openMenu(userPage, 'Book menu');
		await expect(menu.getByRole('menuitem', { name: 'Edit details…' })).toHaveCount(0);
		await menu.getByRole('menuitem', { name: 'Identify…' }).click();
		const identify = userPage.getByRole('dialog', { name: /^Identify “/ });
		// No candidates are stored, so the search has run by itself.
		await expect(identify.getByTestId('candidate')).toContainText('Another made-up candidate');
		await expect(identify.getByLabel('ISBN (optional)')).toBeVisible();
		await expect(identify.getByRole('button', { name: 'Try again' })).toHaveCount(0);
		// A real write by a user who is not an admin.
		await identify.getByRole('button', { name: 'No match' }).click();
		await expect(identify).toHaveCount(0);
		const detail = await (await userPage.request.get(`/api/v1/works/${alice.id}`)).json();
		expect(detail.match_state).toBe('no_match');
		expect(detail.can_identify).toBe(true);
		expect(userProblems.splice(0)).toEqual([]);

		// --- The admin takes it away, next to the other access settings -------------------------
		await adminPage.goto('/admin');
		const row = adminPage
			.getByRole('region', { name: 'Users' })
			.getByRole('listitem')
			.filter({ hasText: reader.name });
		await row.getByRole('button', { name: `Access of ${reader.name}` }).click();
		const access = row.getByTestId('user-access');
		await access.getByLabel('May identify books').uncheck();
		await access.getByRole('button', { name: 'Save access' }).click();
		await expect(access.getByRole('status')).toContainText('Saved');
		await expect(row.getByTestId('access-summary')).toContainText('cannot identify books');
		expect(adminProblems.splice(0)).toEqual([]);

		await userPage.reload();
		menu = await openMenu(userPage, 'Book menu');
		await expect(menu.getByRole('menuitem', { name: 'File details…' })).toBeVisible();
		await expect(menu.getByRole('menuitem', { name: 'Identify…' })).toHaveCount(0);
		expect((await userPage.request.get(`/api/v1/works/${alice.id}/match`)).status()).toBe(404);
		expect(userProblems.splice(0)).toEqual([]);
	} finally {
		await userContext.close();
		await adminContext.close();
	}
});

test('on a phone the sections are behind the menu button and nothing scrolls sideways', async () => {
	const before = page.viewportSize();
	await page.setViewportSize({ width: 390, height: 844 });
	try {
		await page.goto('/');
		const nav = page.getByRole('navigation', { name: 'Main' });
		const toggle = page.getByRole('button', { name: 'Menu' });
		await expect(nav).toBeHidden();
		await expect(toggle).toHaveAttribute('aria-expanded', 'false');
		const wide = () =>
			page.evaluate(
				() => document.documentElement.scrollWidth > document.documentElement.clientWidth
			);
		expect(await wide()).toBe(false);

		await toggle.click();
		await expect(toggle).toHaveAttribute('aria-expanded', 'true');
		await expect(nav.getByRole('link', { name: 'Admin', exact: true })).toBeVisible();
		await page.keyboard.press('Escape');
		await expect(nav).toBeHidden();

		await toggle.click();
		await nav.getByRole('link', { name: 'Journal' }).click();
		await expect(page).toHaveURL(/\/journal$/);
		await expect(page.getByRole('heading', { name: 'Journal', level: 1 })).toBeVisible();
		await expect(nav).toBeHidden();
		expect(await wide()).toBe(false);

		// A tap outside the header (below the open list, which covers the top of the page) closes it too.
		await toggle.click();
		await expect(nav).toBeVisible();
		await page.mouse.click(195, 780);
		await expect(nav).toBeHidden();
	} finally {
		if (before) await page.setViewportSize(before);
	}
});

test('admin: install a dictionary from the web page, then remove it', async () => {
	await page.goto('/admin');
	await expect(page.getByRole('heading', { name: 'Dictionaries' })).toBeVisible();
	await expect(page.getByText('No dictionary installed.')).toBeVisible();
	// No language is added unless it is ticked.
	await expect(page.getByText('Also show each English word in')).toBeHidden();
	await page.getByText('Add languages (optional)').click();
	const portuguese = page.getByRole('checkbox', { name: 'Portuguese', exact: true });
	await expect(portuguese).not.toBeChecked();
	await portuguese.check();
	await page.getByRole('button', { name: 'Add dictionary' }).click();
	await expect(page.getByTestId('dictionary-job')).toContainText('English: installed');
	await expect(page.getByText('Translations: Portuguese')).toBeVisible();
	await page.getByRole('button', { name: 'Manage English' }).click();
	await expect(page.getByRole('menuitem', { name: 'Rebuild' })).toBeVisible();
	await page.getByRole('menuitem', { name: 'Remove' }).click();
	await page
		.getByRole('group', { name: 'Confirm removing English' })
		.getByRole('button', { name: 'Remove' })
		.click();
	await expect(page.getByText('No dictionary installed.')).toBeVisible();
});

test('an invite link makes one account, and only one', async ({ browser }) => {
	await page.goto('/admin');
	const invites = page.getByTestId('invites');
	await invites.getByRole('button', { name: 'Create invite link' }).click();
	await invites.getByLabel('Expires after').selectOption('1');
	await invites.getByRole('button', { name: 'Create link' }).click();
	const link = await invites.getByLabel('Invite link', { exact: true }).inputValue();
	const code = new URL(link).pathname.replace('/invite/', '');
	expect(link).toBe(`${new URL(page.url()).origin}/invite/${code}`);
	await expect(
		invites.getByRole('list', { name: 'Open invites' }).getByRole('listitem')
	).toHaveCount(1);
	await invites.getByRole('button', { name: 'Done' }).click();

	// Somebody without an account opens it.
	const visitor = await browser.newContext({ baseURL });
	const other = await visitor.newPage();
	const seen = watchErrors(other);
	await other.goto(link);
	await expect(other.getByRole('heading', { name: 'Create your moreader account' })).toBeVisible();
	await expect(other.getByRole('link', { name: 'Open in the app' })).toHaveAttribute(
		'href',
		`moreader://invite?server=${encodeURIComponent(new URL(link).origin)}&code=${code}`
	);
	await other.getByLabel('Username').fill('invited');
	await other.getByLabel('Password', { exact: false }).first().fill('a long passphrase');
	await other.getByLabel('Confirm password').fill('a long passphrase!');
	await other.getByRole('button', { name: 'Create account' }).click();
	await expect(other.getByRole('alert')).toHaveText('The two passwords are not the same.');
	await other.getByLabel('Confirm password').fill('a long passphrase');
	await other.getByRole('button', { name: 'Create account' }).click();
	await skipSetup(other);
	await expect(other).toHaveURL(/\/$/);
	await expect(other.getByTestId('cover').first()).toBeVisible();
	expect(seen, seen.join('\n')).toEqual([]);
	await visitor.close();

	// A second time it is just a link that does not work.
	const late = await browser.newContext({ baseURL });
	const second = await late.newPage();
	const errors = watchErrors(
		second,
		(text, url) => /status of 404/.test(text) && url.endsWith('/api/v1/invite/check')
	);
	await second.goto(link);
	await expect(second.getByRole('alert')).toHaveText('This invite link is not valid any more.');
	await expect(second.getByRole('button', { name: 'Create account' })).toHaveCount(0);
	expect(errors, errors.join('\n')).toEqual([]);
	await late.close();

	// The admin's list no longer offers it.
	await page.reload();
	await expect(invites.getByRole('button', { name: 'Create invite link' })).toBeVisible();
	await expect(invites.getByRole('list', { name: 'Open invites' })).toHaveCount(0);
});

test('a new account sees the setup once; its choices follow it to another browser', async ({
	browser
}) => {
	const newcomer = { name: 'newcomer', password: 'e2e-newcomer-pass' };
	const made = await page.request.post('/api/v1/users', {
		headers: CSRF,
		data: { username: newcomer.name, password: newcomer.password }
	});
	expect(made.status(), await made.text()).toBe(201);

	const first = await browser.newContext({ baseURL });
	const second = await browser.newContext({ baseURL });
	try {
		const setup = await first.newPage();
		const seen = watchErrors(setup);
		await submitLogin(setup, newcomer.name, newcomer.password);
		await expect(setup).toHaveURL(/\/welcome$/);
		await expect(setup.getByRole('heading', { name: 'Welcome to moreader' })).toBeVisible();
		// Both choices show at once.
		await setup.getByRole('radio', { name: 'Português (Brasil)' }).check();
		await expect(setup.getByRole('heading', { name: 'Boas-vindas ao moreader' })).toBeVisible();
		await setup.getByRole('radio', { name: 'Escuro' }).check();
		await expect(setup.locator('html')).toHaveAttribute('data-theme', 'dark');
		await setup.getByRole('button', { name: 'Continuar' }).click();
		await expect(setup.getByRole('heading', { name: 'Biblioteca', level: 1 })).toBeAttached();

		// A reload keeps it, and the setup does not come back, not even when asked for.
		await setup.goto('/welcome');
		await expect(setup).toHaveURL(/\/$/);
		await expect(setup.getByRole('heading', { name: 'Biblioteca', level: 1 })).toBeAttached();
		await expect(setup.locator('html')).toHaveAttribute('data-theme', 'dark');

		// Another browser, with nothing of its own saved: signing in brings the account's choices.
		const elsewhere = await second.newPage();
		const seenToo = watchErrors(elsewhere);
		await submitLogin(elsewhere, newcomer.name, newcomer.password);
		await expect(elsewhere.getByRole('heading', { name: 'Biblioteca', level: 1 })).toBeAttached();
		await expect(elsewhere).toHaveURL(/\/$/);
		await expect(elsewhere.locator('html')).toHaveAttribute('lang', 'pt-BR');
		await expect(elsewhere.locator('html')).toHaveAttribute('data-theme', 'dark');
		expect(seen, seen.join('\n')).toEqual([]);
		expect(seenToo, seenToo.join('\n')).toEqual([]);
	} finally {
		await first.close();
		await second.close();
	}
});

test('delete a book once the library allows it, find it in the trash, restore it', async () => {
	const book = (await listTitles(page.request)).find((w) => /frankenstein/i.test(w.title))!;
	const openGear = async () => {
		await page.goto(`/works/${book.id}`);
		await page.getByRole('button', { name: 'Book menu' }).click();
	};
	await openGear();
	await expect(page.getByRole('menuitem', { name: 'Merge into…' })).toBeVisible();
	await expect(page.getByRole('menuitem', { name: 'Delete…' })).toHaveCount(0);

	// --- Allow it ------------------------------------------------------------------------------
	await page.goto('/admin');
	const trash = page.getByRole('region', { name: 'Trash' });
	await expect(page.getByRole('button', { name: 'Edit Books', exact: true })).toBeVisible();
	await expect(trash).toHaveCount(0);
	await page.getByRole('button', { name: 'Edit Books', exact: true }).click();
	await page.getByLabel('Allow deleting books').check();
	await page.getByRole('button', { name: 'Save', exact: true }).click();
	await expect(trash).toContainText('The trash is empty.');

	// --- Delete it -----------------------------------------------------------------------------
	await openGear();
	await page.getByRole('menuitem', { name: 'Delete…' }).click();
	const dialog = page.getByRole('dialog');
	await expect(dialog.getByTestId('delete-files')).toContainText('Frankenstein.epub');
	await expect(dialog).toContainText('disappears for every user');
	await dialog.getByRole('button', { name: 'Move to trash' }).click();
	await expect(page.getByRole('heading', { name: /is in the trash/ })).toBeVisible();
	expect((await listTitles(page.request)).some((w) => w.id === book.id)).toBe(false);

	// --- Restore it ----------------------------------------------------------------------------
	await page.getByRole('link', { name: 'Trash', exact: true }).click();
	const entry = trash.getByRole('listitem').filter({ hasText: book.title });
	await expect(entry).toContainText('30 days left');
	await entry.getByRole('button', { name: /^Delete for good/ }).click();
	await entry.getByRole('button', { name: 'Cancel' }).click();
	await entry.getByRole('button', { name: /^Restore/ }).click();
	await expect(trash).toContainText('is back in the library');
	await expect(trash).toContainText('The trash is empty.');
	expect((await listTitles(page.request)).some((w) => w.id === book.id)).toBe(true);
	await page.goto(`/works/${book.id}`);
	await expect(page.getByRole('heading', { name: book.title, level: 1 })).toBeVisible();
});

test('a repeated page: hidden from the reader and from the series, by who may identify', async ({
	browser
}) => {
	const created = await page.request.post('/api/v1/libraries', {
		headers: CSRF,
		data: { name: 'Echoes', root: process.env.E2E_ECHO_LIBRARY ?? '' }
	});
	expect(created.status(), await created.text()).toBe(201);
	const library = (await created.json()).id as number;
	const scan = await page.request.post(`/api/v1/libraries/${library}/scan`, { headers: CSRF });
	expect(scan.status()).toBe(202);
	const echoes = async () =>
		(await (await page.request.get(`/api/v1/works?library_id=${library}`)).json())
			.items as WorkTitle[];
	await expect.poll(async () => (await echoes()).length, { timeout: 60_000 }).toBe(3);
	const volumes: { item: number; series: number; title: string }[] = [];
	for (const work of await echoes()) {
		const detail = await (await page.request.get(`/api/v1/works/${work.id}`)).json();
		const item = (detail.items as WorkItem[]).find((i) => i.kind === 'comic')!;
		volumes.push({ item: item.id, series: detail.series.id, title: work.title });
	}
	volumes.sort((a, b) => a.title.localeCompare(b.title));
	const [first, second] = volumes;

	// Taller than wide: one page at a time.
	const on = await context.newPage();
	await on.setViewportSize({ width: 800, height: 1000 });
	const errors = watchErrors(on);
	const reader = on.getByTestId('comic-reader');
	const counter = (text: string) => reader.getByText(text, { exact: true });
	const open = async (item: number) => {
		await on.goto(`/read/${item}`);
		await expect(on.getByRole('button', { name: 'Save a clipping' })).toBeEnabled({
			timeout: 30_000
		});
		await on.keyboard.press('Home');
		await expect(counter('1 / 6')).toBeVisible();
	};
	const menu = () => on.getByRole('button', { name: 'Save a clipping' }).click();

	await open(first.item);
	await on.keyboard.press('PageDown');
	await expect(counter('2 / 6')).toBeVisible();
	await menu();
	await on.getByRole('menuitem', { name: 'Hide this page' }).click();
	const question = on.getByRole('dialog', { name: 'Hide this page?' });
	await expect(question).toContainText('It is in 3 comics of this series.');
	await question.getByRole('button', { name: 'Hide', exact: true }).click();
	// On to the next page, and the hidden one is not turned to any more. Pages keep their numbers.
	await expect(counter('3 / 6')).toBeVisible();
	await on.keyboard.press('PageUp');
	await expect(counter('1 / 6')).toBeVisible();
	await on.keyboard.press('PageDown');
	await expect(counter('3 / 6')).toBeVisible();
	await on.keyboard.press('End');
	await expect(counter('6 / 6')).toBeVisible();

	await on.getByRole('status').getByRole('button', { name: 'Undo' }).click();
	await expect(on.getByText('Page hidden.')).toHaveCount(0);
	await on.keyboard.press('Home');
	await on.keyboard.press('PageDown');
	await expect(counter('2 / 6')).toBeVisible();

	// The series page: the picture is listed, hidden and shown there.
	await on.goto(`/series/${first.series}`);
	await on.getByRole('button', { name: 'Series menu' }).click();
	await on.getByRole('menuitem', { name: 'Repeated pages…' }).click();
	const list = on.getByRole('dialog', { name: 'Repeated pages' });
	await expect(list.getByRole('listitem')).toHaveCount(1);
	await expect(list).toContainText('In 3 comics');
	await list.getByRole('button', { name: 'Hide', exact: true }).click();
	await expect(list.getByRole('button', { name: 'Show', exact: true })).toBeVisible();
	await expect(list).toContainText('Hidden page');
	// Another volume of the series skips it too.
	await open(second.item);
	await on.keyboard.press('PageDown');
	await expect(counter('3 / 6')).toBeVisible();

	await on.goto(`/series/${first.series}`);
	await on.getByRole('button', { name: 'Series menu' }).click();
	await on.getByRole('menuitem', { name: 'Repeated pages…' }).click();
	await list.getByRole('button', { name: 'Show', exact: true }).click();
	await expect(list.getByRole('button', { name: 'Hide', exact: true })).toBeVisible();
	await open(second.item);
	await on.keyboard.press('PageDown');
	await expect(counter('2 / 6')).toBeVisible();
	expect(errors, errors.join('\n')).toEqual([]);
	await on.close();

	// Someone who may not identify has neither entry.
	const name = 'e2e-no-identify';
	const secret = 'e2e-no-identify-password-1';
	const made = await page.request.post('/api/v1/users', {
		headers: CSRF,
		data: { username: name, password: secret }
	});
	expect(made.status(), await made.text()).toBe(201);
	const id = (await made.json()).id as number;
	const patched = await page.request.patch(`/api/v1/users/${id}`, {
		headers: CSRF,
		data: { can_identify: false }
	});
	expect(patched.status(), await patched.text()).toBe(200);
	const other = await browser.newContext({ baseURL, viewport: { width: 800, height: 1000 } });
	const theirs = await other.newPage();
	const seen = watchErrors(theirs);
	await logIn(theirs, name, secret);
	await theirs.goto(`/read/${first.item}`);
	const save = theirs.getByRole('button', { name: 'Save a clipping' });
	await expect(save).toBeEnabled({ timeout: 30_000 });
	await theirs.keyboard.press('Home');
	await theirs.keyboard.press('PageDown');
	await save.click();
	await expect(theirs.getByRole('menuitem', { name: /^Save page/ })).toBeVisible();
	await expect(theirs.getByRole('menuitem', { name: /^Hide/ })).toHaveCount(0);
	await theirs.goto(`/series/${first.series}`);
	await expect(theirs.getByRole('heading', { name: 'Echo Series', level: 1 })).toBeVisible();
	await expect(theirs.getByTestId('series-gear')).toHaveCount(0);
	expect(seen, seen.join('\n')).toEqual([]);
	await other.close();
	expect((await page.request.delete(`/api/v1/users/${id}`, { headers: CSRF })).ok()).toBe(true);
});

test('the language can be changed to Portuguese and back', async () => {
	await page.goto('/settings');
	await page.getByRole('combobox', { name: 'Language', exact: true }).selectOption('pt-BR');
	// The page follows at once.
	await expect(page.getByRole('heading', { name: 'Configurações', level: 1 })).toBeVisible();
	await expect(page.locator('html')).toHaveAttribute('lang', 'pt-BR');
	await expect(page.getByRole('heading', { name: 'Alterar senha' })).toBeVisible();
	await expect(page.getByRole('link', { name: 'Biblioteca' })).toBeVisible();

	// The choice stays after a reload.
	await page.goto('/');
	await expect(page.getByRole('heading', { name: 'Biblioteca', level: 1 })).toBeAttached();
	await expect(page.getByPlaceholder('Buscar título, autor ou série…')).toBeVisible();
	await expect(page.getByRole('status').filter({ hasText: /\d+ livros?/ })).toBeVisible();

	// Back to what the browser says (the tests run in en-US).
	await page.goto('/settings');
	await page.getByRole('combobox', { name: 'Idioma', exact: true }).selectOption('');
	await expect(page.getByRole('heading', { name: 'Settings', level: 1 })).toBeVisible();
	await expect(page.locator('html')).toHaveAttribute('lang', 'en');
});

test('admin: duplicate books are found, and can be said to be different', async () => {
	await page.goto('/admin');
	await page.getByRole('link', { name: 'Find duplicates' }).click();
	await expect(page.getByRole('heading', { name: 'Duplicate books', level: 1 })).toBeVisible();
	const groups = page.getByTestId('duplicate-group');
	await expect(page.getByTestId('no-duplicates').or(groups.first())).toBeVisible();

	// Two ebooks are given one title and author (this is the last step that looks at them). Two of
	// different titles: an earlier step split a PDF off "Alice", and what a person split apart is
	// never suggested again.
	const ebooks: number[] = [];
	const titles = new Set<string>();
	for (const work of await listTitles(page.request)) {
		const detail = await (await page.request.get(`/api/v1/works/${work.id}`)).json();
		const kinds = (detail.items as WorkItem[]).map((i) => i.kind);
		if (titles.has(work.title) || kinds.length === 0) continue;
		if (!kinds.every((k) => k === 'epub' || k === 'pdf')) continue;
		titles.add(work.title);
		ebooks.push(work.id);
	}
	expect(ebooks.length).toBeGreaterThan(1);
	const title = 'A story that is here twice';
	for (const id of ebooks.slice(0, 2)) {
		const edited = await page.request.patch(`/api/v1/works/${id}`, {
			headers: CSRF,
			data: {
				title,
				subtitle: null,
				authors: ['Twin Writer'],
				series: null,
				language: null,
				isbn: null,
				asin: null
			}
		});
		expect(edited.status(), await edited.text()).toBe(200);
	}

	// On a phone: nothing sticks out, and the keyboard does it.
	const size = page.viewportSize()!;
	await page.setViewportSize({ width: 390, height: 800 });
	await page.reload();
	const group = groups.filter({ hasText: title });
	await expect(group).toHaveCount(1);
	await expect(group.getByRole('heading', { level: 2 })).toHaveText(
		'Nearly the same title and the same author'
	);
	await expect(group.getByRole('article')).toHaveCount(2);
	expect(
		await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)
	).toBeLessThanOrEqual(0);
	await group.getByRole('button', { name: 'Merge into one…' }).press('Enter');
	const merge = page.getByRole('dialog', { name: 'Which book stays?' });
	await expect(merge.getByRole('radio')).toHaveCount(2);
	await page.keyboard.press('Escape');
	await expect(merge).toHaveCount(0);
	await group.getByRole('button', { name: 'These are different' }).press('Enter');
	await expect(group).toHaveCount(0);
	await page.reload();
	await expect(page.getByTestId('no-duplicates').or(groups.first())).toBeVisible();
	await expect(groups.filter({ hasText: title })).toHaveCount(0);
	await page.setViewportSize(size);
});

test('Continue has one card for a book, and the book page a button for each of its formats', async () => {
	// The Raven, as an ebook and as an audiobook, made one book.
	const list = await (await page.request.get('/api/v1/works?limit=100&q=raven')).json();
	const ravens = [] as { id: number; title: string; items: WorkItem[] }[];
	for (const work of list.items as WorkRow[])
		ravens.push(await (await page.request.get(`/api/v1/works/${work.id}`)).json());
	const read = ravens.find((w) => w.items.some((i) => i.kind === 'epub'))!;
	const heard = ravens.find((w) => w.items.some((i) => i.kind === 'audio' && i.files_count === 1))!;
	if (read.id !== heard.id) {
		const merged = await page.request.post('/api/v1/works/merge', {
			headers: CSRF,
			data: { into: read.id, from: [heard.id] }
		});
		expect(merged.ok(), await merged.text()).toBe(true);
	}
	const ebook = read.items.find((i) => i.kind === 'epub')!.id;
	const audio = heard.items.find((i) => i.kind === 'audio' && i.files_count === 1)!.id;
	const at = (progression: number) => ({
		locator: { href: 'somewhere', type: 'text/html', locations: { totalProgression: progression } },
		percent: progression * 100
	});
	await setProgress(page, audio, { locator: { position_s: 65 }, percent: 12, position_s: 65 });
	await setProgress(page, ebook, at(0.6));

	// One card: a click opens the ebook, the round button the audiobook.
	await page.goto('/');
	const card = page
		.getByTestId('continue-row')
		.getByRole('listitem')
		.filter({ has: page.getByText(read.title, { exact: true }) });
	await expect(card).toHaveCount(1);
	await expect(card).toContainText('Reading · 60%');
	await expect(card.getByRole('link')).toHaveAttribute('href', `/read/${ebook}`);
	const listen = card.getByRole('button', { name: `Continue listening to ${read.title}` });
	const box = (await listen.boundingBox())!;
	expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(44);
	await listen.click();
	await expect(listen).toHaveAttribute('aria-pressed', 'true');
	await listen.click();

	// The book page: one button to read, one to listen.
	await page.goto(`/works/${read.id}`);
	const actions = page.getByTestId('book-actions');
	await expect(actions.getByRole('link', { name: 'Read · 60%' })).toHaveAttribute(
		'href',
		`/read/${ebook}`
	);
	await expect(actions.getByRole('button', { name: /^(Listen|Resume|Pause)/ })).toBeVisible();

	// A place of an earlier reading does not count for the "Next" of Continue; a later one does.
	const place = page.getByRole('slider', { name: 'Position in the book' });
	const now = Math.floor(Date.now() / 1000);
	await page.goto(`/read/${ebook}?since=${now - 3600}`);
	await expect(place).toBeEnabled();
	await expect(place).toHaveValue(/^[5-6]\d\d$/);
	await page.goto(`/read/${ebook}?since=${now + 60}`);
	await expect(place).toBeEnabled();
	await expect(place).toHaveValue(/^\d{1,2}$/);
	// Only opened: nothing was written over the place until a page is turned.
	await page.goto('/');
	expect((await progressOf(page, ebook))?.percent).toBe(60);
});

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
