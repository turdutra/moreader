// Starts the moreader server for the smoke test and stops it afterwards.
//
// - the binary comes from MOREADER_BIN (`just web-e2e` builds it first);
// - it runs on a free port with a temp config folder, an admin from the environment and a temp COPY
//   of fixtures/library (the server never writes to a library, but the test must not depend on it);
// - the setup returns when /healthz answers and the startup scan has finished (the scan status API
//   says `idle` with a finish time), so the tests start with a filled library.
//
// It publishes E2E_BASE_URL, E2E_ADMIN_USER, E2E_ADMIN_PASSWORD, E2E_EXTRA_LIBRARY (an empty folder
// the test may add as a second library) and E2E_COMICS_LIBRARY (a folder with one tiny comic, to be
// added as a library by the test that needs it: the server's own library holds no comic) and
// E2E_ECHO_LIBRARY (three volumes that share a credits page) for the test workers.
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
import { createServer as createHttpServer } from 'node:http';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { crc32, deflateSync } from 'node:zlib';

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

/**
 * An EPUB with every kind of note: a footnote the page hides, a raised number that leads to an
 * unmarked note in another chapter, and an ordinary link to a chapter.
 */
export function notesEpub(): Buffer {
	const page = (title: string, body: string) =>
		'<?xml version="1.0" encoding="UTF-8"?>\n<html xmlns="http://www.w3.org/1999/xhtml" ' +
		`xmlns:epub="http://www.idpf.org/2007/ops" lang="en"><head><title>${title}</title></head>` +
		`<body><h1>${title}</h1>${body}</body></html>`;
	const filler = '<p>Filler so that the chapter has several pages. </p>'.repeat(150);
	const files: Record<string, string> = {
		'one.xhtml': page(
			'One',
			'<p>A marked note<a epub:type="noteref" href="#fn1">1</a>, a raised one' +
				'<a href="notes.xhtml#n2"><sup>2</sup></a> and <a href="two.xhtml">chapter two</a>.</p>' +
				'<aside epub:type="footnote" id="fn1"><p>The hidden <i>footnote</i>.</p></aside>' +
				filler
		),
		'two.xhtml': page('Two', filler),
		'notes.xhtml': page('Notes', '<p id="n1">1. Another.</p><p id="n2">2. The endnote.</p>')
	};
	const names = Object.keys(files);
	const opf =
		'<?xml version="1.0" encoding="UTF-8"?>\n<package xmlns="http://www.idpf.org/2007/opf" ' +
		'version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">' +
		'<dc:identifier id="id">notes</dc:identifier><dc:title>Notes</dc:title><dc:language>en' +
		'</dc:language></metadata><manifest>' +
		'<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>' +
		names
			.map((n, i) => `<item id="c${i}" href="${n}" media-type="application/xhtml+xml"/>`)
			.join('') +
		`</manifest><spine>${names.map((_, i) => `<itemref idref="c${i}"/>`).join('')}</spine></package>`;
	const nav = page(
		'Contents',
		`<nav epub:type="toc"><ol>${names
			.map((n) => `<li><a href="${n}">${n.replace('.xhtml', '')}</a></li>`)
			.join('')}</ol></nav>`
	);
	const container =
		'<?xml version="1.0"?>\n<container version="1.0" ' +
		'xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile ' +
		'full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>';
	return zipStored(
		Object.entries({
			mimetype: 'application/epub+zip',
			'META-INF/container.xml': container,
			'book.opf': opf,
			'nav.xhtml': nav,
			...files
		}).map(([name, text]) => ({ name, data: Buffer.from(text, 'utf8') }))
	);
}

/** A solid-colour PNG (8-bit RGB), `width` x `height` pixels. */
export function tinyPng(
	width: number,
	height: number,
	[r, g, b]: [number, number, number]
): Buffer {
	const chunk = (type: string, data: Buffer) => {
		const head = Buffer.alloc(8);
		head.writeUInt32BE(data.length, 0);
		head.write(type, 4, 'latin1');
		const crc = Buffer.alloc(4);
		crc.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), data])), 0);
		return Buffer.concat([head, data, crc]);
	};
	const header = Buffer.alloc(13);
	header.writeUInt32BE(width, 0);
	header.writeUInt32BE(height, 4);
	header.set([8, 2, 0, 0, 0], 8); // 8 bit, RGB, deflate, no filter method, no interlace
	const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array(width).fill([r, g, b]).flat())]);
	const raw = Buffer.concat(Array.from({ length: height }, () => row));
	return Buffer.concat([
		Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
		chunk('IHDR', header),
		chunk('IDAT', deflateSync(raw)),
		chunk('IEND', Buffer.alloc(0))
	]);
}

/** A ZIP file with the entries stored as they are (no compression). */
export function zipStored(entries: { name: string; data: Buffer }[]): Buffer {
	const parts: Buffer[] = [];
	const central: Buffer[] = [];
	let offset = 0;
	for (const { name, data } of entries) {
		const nameBytes = Buffer.from(name, 'utf8');
		const crc = crc32(data);
		const local = Buffer.alloc(30);
		local.writeUInt32LE(0x04034b50, 0);
		local.writeUInt16LE(20, 4); // version needed
		local.writeUInt16LE(0x0800, 6); // UTF-8 names
		local.writeUInt32LE(crc, 14);
		local.writeUInt32LE(data.length, 18);
		local.writeUInt32LE(data.length, 22);
		local.writeUInt16LE(nameBytes.length, 26);
		parts.push(local, nameBytes, data);
		const entry = Buffer.alloc(46);
		entry.writeUInt32LE(0x02014b50, 0);
		entry.writeUInt16LE(20, 4);
		entry.writeUInt16LE(20, 6);
		entry.writeUInt16LE(0x0800, 8);
		entry.writeUInt32LE(crc, 16);
		entry.writeUInt32LE(data.length, 20);
		entry.writeUInt32LE(data.length, 24);
		entry.writeUInt16LE(nameBytes.length, 28);
		entry.writeUInt32LE(offset, 42);
		central.push(entry, nameBytes);
		offset += local.length + nameBytes.length + data.length;
	}
	const directory = Buffer.concat(central);
	const end = Buffer.alloc(22);
	end.writeUInt32LE(0x06054b50, 0);
	end.writeUInt16LE(entries.length, 8);
	end.writeUInt16LE(entries.length, 10);
	end.writeUInt32LE(directory.length, 12);
	end.writeUInt32LE(offset, 16);
	return Buffer.concat([...parts, directory, end]);
}

/** A comic book archive (CBZ) with four tiny pages and a `ComicInfo.xml` (series and number). */
export function tinyComic(): Buffer {
	const comicInfo =
		'<?xml version="1.0" encoding="utf-8"?>\n<ComicInfo>\n' +
		'<Title>Tiny Comic</Title><Series>Tiny Series</Series><Number>1</Number><Volume>1</Volume>\n' +
		'<Writer>E2E Writer</Writer><PageCount>4</PageCount>\n</ComicInfo>\n';
	const colours: [number, number, number][] = [
		[200, 40, 40],
		[40, 160, 60],
		[40, 80, 200],
		[220, 200, 40]
	];
	return zipStored([
		{ name: 'ComicInfo.xml', data: Buffer.from(comicInfo, 'utf8') },
		...colours.map((colour, i) => ({
			name: `page-${String(i + 1).padStart(2, '0')}.png`,
			data: tinyPng(60, 90, colour)
		}))
	]);
}

/**
 * A six-page volume of "Echo Series": its own cover and pages, and on page 2 the same credits picture
 * as every other volume (ADR 0039 slice 13).
 */
export function echoComic(volume: number): Buffer {
	const comicInfo =
		'<?xml version="1.0" encoding="utf-8"?>\n<ComicInfo>\n' +
		`<Series>Echo Series</Series><Number>${volume}</Number><Volume>${volume}</Volume>\n` +
		'</ComicInfo>\n';
	const credits = tinyPng(60, 90, [250, 250, 250]);
	return zipStored([
		{ name: 'ComicInfo.xml', data: Buffer.from(comicInfo, 'utf8') },
		...Array.from({ length: 6 }, (_, i) => ({
			name: `page-${String(i + 1).padStart(2, '0')}.png`,
			data: i === 1 ? credits : tinyPng(60, 90, [volume * 60, i * 40, 90])
		}))
	]);
}

/**
 * A stand-in for kaikki.org on this machine: it serves the dictionary fixture as the English file,
 * so that the server can "download" it without a network.
 */
function fakeKaikki(): Promise<{ base: string; close: () => void }> {
	const english = readFileSync(
		resolve(import.meta.dirname, '../../fixtures/dictionary/en-sample.jsonl')
	);
	const server = createHttpServer((request, response) => {
		if (request.url !== '/dictionary/English/kaikki.org-dictionary-English.jsonl') {
			response.writeHead(404).end();
			return;
		}
		response.writeHead(200, { 'content-length': english.length }).end(english);
	});
	return new Promise((done, fail) => {
		server.once('error', fail);
		server.listen(0, '127.0.0.1', () => {
			const address = server.address();
			const port = typeof address === 'object' && address ? address.port : 0;
			done({
				base: `http://127.0.0.1:${port}/dictionary`,
				close: () => {
					server.closeAllConnections();
					server.close();
				}
			});
		});
	});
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
	const comics = join(work, 'comics-library');
	mkdirSync(config);
	mkdirSync(extra);
	mkdirSync(comics);
	// Keep the modification times: the scanner skips files younger than a few seconds (they might
	// still be copied), which a plain copy would be.
	cpSync(fixtures, library, { recursive: true, preserveTimestamps: true });
	// The public domain fixtures have no PDF: add a tiny one (an hour old, for the same reason).
	const pdf = join(library, 'Tiny Test PDF.pdf');
	writeFileSync(pdf, tinyPdf());
	const hourAgo = new Date(Date.now() - 3_600_000);
	utimesSync(pdf, hourAgo, hourAgo);
	// The tiny comic goes into a folder of its own that a test adds as a library when it needs it
	// (the first test counts the books of the main library and has no comic to open).
	const comic = join(comics, 'Tiny Comic 01.cbz');
	writeFileSync(comic, tinyComic());
	utimesSync(comic, hourAgo, hourAgo);
	const echoes = join(work, 'echo-library');
	mkdirSync(echoes);
	for (const volume of [1, 2, 3]) {
		const file = join(echoes, `Echo Series ${volume}.cbz`);
		writeFileSync(file, echoComic(volume));
		utimesSync(file, hourAgo, hourAgo);
	}

	const kaikki = await fakeKaikki();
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
		kaikki.close();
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
				MOREADER_DICT_SOURCE_URL: kaikki.base,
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
	process.env.E2E_COMICS_LIBRARY = comics;
	process.env.E2E_ECHO_LIBRARY = echoes;
	return stop;
}
