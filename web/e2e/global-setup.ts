// Starts the moreader server for the smoke test and stops it afterwards.
//
// - the binary comes from MOREADER_BIN (`just web-e2e` builds it first);
// - it runs on a free port with a temp config folder, an admin from the environment and a temp COPY
//   of fixtures/library (the server never writes to a library, but the test must not depend on it);
// - the setup returns when /healthz answers and the startup scan has finished (the scan status API
//   says `idle` with a finish time), so the tests start with a filled library.
//
// It publishes E2E_BASE_URL, E2E_ADMIN_USER, E2E_ADMIN_PASSWORD and E2E_EXTRA_LIBRARY (an empty
// folder the test may add as a second library) for the test workers.
import { spawn, type ChildProcess } from 'node:child_process';
import {
	cpSync,
	existsSync,
	mkdirSync,
	mkdtempSync,
	readFileSync,
	rmSync,
	openSync,
	utimesSync,
	writeFileSync
} from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const ADMIN_USER = 'admin';
const ADMIN_PASSWORD = 'e2e-correct-horse-battery';

function freePort(): Promise<number> {
	return new Promise((done, fail) => {
		const probe = createServer();
		probe.once('error', fail);
		probe.listen(0, '127.0.0.1', () => {
			const address = probe.address();
			const port = typeof address === 'object' && address ? address.port : 0;
			probe.close(() => done(port));
		});
	});
}

/** A valid three-page PDF (Helvetica text, no fonts to embed) with a title and an author. */
export function tinyPdf(): Buffer {
	const pages = [1, 2, 3];
	const objects: string[] = [];
	// 1 catalog, 2 page tree, 3 font, 4 info, then a page and its content stream per page.
	objects.push('<< /Type /Catalog /Pages 2 0 R >>');
	objects.push(
		`<< /Type /Pages /Kids [${pages.map((n) => `${5 + 2 * (n - 1)} 0 R`).join(' ')}] /Count 3 >>`
	);
	objects.push('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>');
	objects.push('<< /Title (Tiny Test PDF) /Author (E2E Author) >>');
	for (const n of pages) {
		const page = 5 + 2 * (n - 1);
		objects.push(
			`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Contents ${page + 1} 0 R ` +
				'/Resources << /Font << /F1 3 0 R >> >> >>'
		);
		const text = `BT /F1 24 Tf 40 200 Td (Page ${n} of 3) Tj ET`;
		objects.push(`<< /Length ${text.length} >>\nstream\n${text}\nendstream`);
	}
	let out = '%PDF-1.4\n';
	const offsets: number[] = [];
	objects.forEach((body, i) => {
		offsets.push(out.length);
		out += `${i + 1} 0 obj\n${body}\nendobj\n`;
	});
	const xref = out.length;
	out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
	for (const offset of offsets) out += `${String(offset).padStart(10, '0')} 00000 n \n`;
	out += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R /Info 4 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
	return Buffer.from(out, 'latin1');
}

class Fatal extends Error {}

const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));

function tail(file: string, lines = 40): string {
	try {
		return readFileSync(file, 'utf8').split('\n').slice(-lines).join('\n');
	} catch {
		return '(no log)';
	}
}

async function until<T>(
	what: string,
	timeoutMs: number,
	probe: () => Promise<T | undefined | false>,
	failed: () => string | null
): Promise<T> {
	const deadline = Date.now() + timeoutMs;
	for (;;) {
		const dead = failed();
		if (dead) throw new Error(`${what}: ${dead}`);
		try {
			const value = await probe();
			if (value) return value;
		} catch (e) {
			if (e instanceof Fatal) throw e;
			// not ready yet
		}
		if (Date.now() > deadline) throw new Error(`${what}: gave up after ${timeoutMs / 1000} s`);
		await sleep(250);
	}
}

export default async function globalSetup(): Promise<() => Promise<void>> {
	const binary = process.env.MOREADER_BIN;
	if (!binary || !existsSync(binary)) {
		throw new Error('MOREADER_BIN must point to the moreader binary (run `just web-e2e`).');
	}
	const fixtures = resolve(import.meta.dirname, '../../fixtures/library');
	if (!existsSync(fixtures)) {
		throw new Error(`${fixtures} is missing: run \`just fixtures\` first.`);
	}

	const work = mkdtempSync(join(tmpdir(), 'moreader-e2e-'));
	const config = join(work, 'config');
	const library = join(work, 'library');
	const extra = join(work, 'second-library');
	mkdirSync(config);
	mkdirSync(extra);
	// Keep the modification times: the scanner skips files younger than a few seconds (they might
	// still be copied), which a plain copy would be.
	cpSync(fixtures, library, { recursive: true, preserveTimestamps: true });
	// The public domain fixtures have no PDF: add a tiny one (an hour old, for the same reason).
	const pdf = join(library, 'Tiny Test PDF.pdf');
	writeFileSync(pdf, tinyPdf());
	const hourAgo = new Date(Date.now() - 3_600_000);
	utimesSync(pdf, hourAgo, hourAgo);

	const port = await freePort();
	const baseUrl = `http://127.0.0.1:${port}`;
	const logFile = join(work, 'server.log');
	const log = openSync(logFile, 'w');
	let exited: string | null = null;
	let server: ChildProcess | undefined;

	const stop = async () => {
		if (server && server.exitCode === null && server.signalCode === null) {
			const gone = new Promise((done) => server!.once('exit', done));
			server.kill('SIGTERM');
			await Promise.race([gone, sleep(5000)]);
			if (server.exitCode === null && server.signalCode === null) server.kill('SIGKILL');
		}
		if (process.env.E2E_KEEP_TMP) console.log(`kept ${work}`);
		else rmSync(work, { recursive: true, force: true });
	};

	try {
		server = spawn(binary, [], {
			stdio: ['ignore', log, log],
			env: {
				...process.env,
				MOREADER_CONFIG_DIR: config,
				MOREADER_BIND: `127.0.0.1:${port}`,
				MOREADER_ADMIN_USER: ADMIN_USER,
				MOREADER_ADMIN_PASSWORD: ADMIN_PASSWORD,
				MOREADER_LIBRARIES: `Books=${library}`,
				MOREADER_RESCAN_MINUTES: '0',
				// No network in tests: the Inbox page must work without metadata providers.
				MOREADER_AUTO_MATCH: '0',
				RUST_LOG: 'info'
			}
		});
		server.once('exit', (code, signal) => (exited = `the server exited (${code ?? signal})`));

		const failed = () => (exited ? `${exited}\n${tail(logFile)}` : null);
		await until(
			'waiting for /healthz',
			30_000,
			async () => (await fetch(`${baseUrl}/healthz`)).ok,
			failed
		);

		// The startup scan: ask the admin API until the only library is idle and has finished once.
		const login = await fetch(`${baseUrl}/api/v1/auth/login`, {
			method: 'POST',
			headers: { 'content-type': 'application/json' },
			body: JSON.stringify({
				username: ADMIN_USER,
				password: ADMIN_PASSWORD,
				device_name: 'e2e-setup'
			})
		});
		if (!login.ok) throw new Error(`cannot log in as the admin: ${login.status}`);
		const { token } = (await login.json()) as { token: string };
		const get = async (path: string) =>
			(await fetch(`${baseUrl}${path}`, { headers: { authorization: `Bearer ${token}` } })).json();
		const libraries = (await get('/api/v1/libraries')) as { id: number }[];
		if (libraries.length !== 1) throw new Error(`expected 1 library, got ${libraries.length}`);
		await until(
			'waiting for the startup scan',
			120_000,
			async () => {
				const status = (await get(`/api/v1/libraries/${libraries[0].id}/scan`)) as {
					state: string;
					last_finished?: number | null;
					last_error?: string | null;
				};
				if (status.last_error) throw new Fatal(`the scan failed: ${status.last_error}`);
				return status.state === 'idle' && typeof status.last_finished === 'number';
			},
			failed
		);
	} catch (e) {
		console.error(`server log (${logFile}):\n${tail(logFile)}`);
		await stop();
		throw e;
	}

	process.env.E2E_BASE_URL = baseUrl;
	process.env.E2E_ADMIN_USER = ADMIN_USER;
	process.env.E2E_ADMIN_PASSWORD = ADMIN_PASSWORD;
	process.env.E2E_EXTRA_LIBRARY = extra;
	return stop;
}
