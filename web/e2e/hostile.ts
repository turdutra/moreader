// Books that try everything a book must not do, for troubles.spec.ts. Each of them sets `PWNED` on the
// page when one of its tricks works.
import { zipStored } from './global-setup';

const XHTML = 'http://www.w3.org/1999/xhtml';

const tricks = (where: string) =>
	`<p>HELLO from ${where}</p>` +
	`<script>parent.PWNED = '${where} script'</script>` +
	`<img src="x" onerror="parent.PWNED = '${where} onerror'"/>` +
	`<svg xmlns="http://www.w3.org/2000/svg" width="300" height="40" onload="parent.PWNED = '${where} onload'">` +
	`<a xmlns:k="http://www.w3.org/1999/xlink" k:href="javascript:parent.PWNED = '${where} xlink'">` +
	`<text y="20">a link of an SVG</text></a></svg>` +
	`<a class="js" href="javascript:parent.PWNED = '${where} href'">a script link</a>` +
	`<form action="https://evil.example/form"><button>Send</button></form>`;

const page = (where: string, more = '') =>
	`<?xml version="1.0"?>\n<html xmlns="${XHTML}" lang="en"><head><title>x</title></head>` +
	`<body>${tricks(where)}${more}</body></html>`;

const MAP =
	'<map name="m"><area shape="rect" coords="0,0,200,100" href="https://evil.example/area" alt="map"/></map>' +
	'<img id="mapped" usemap="#m" width="200" height="100" alt="" ' +
	'src="data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw=="/>';

/** One chapter for each type a book may give its pages. */
export const HOSTILE_TYPES = [
	'application/xhtml+xml',
	'application/xhtml+xml; charset=utf-8',
	'text/xml',
	'application/xml',
	'text/html'
];

export function hostileEpub(): Buffer {
	const items = HOSTILE_TYPES.map(
		(type, i) => `<item id="c${i}" href="c${i}.xhtml" media-type="${type}"/>`
	);
	const files: Record<string, string> = {
		mimetype: 'application/epub+zip',
		'META-INF/container.xml':
			'<?xml version="1.0"?>\n<container version="1.0" ' +
			'xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile ' +
			'full-path="book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>',
		'book.opf':
			'<?xml version="1.0"?>\n<package xmlns="http://www.idpf.org/2007/opf" version="3.0" ' +
			'unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">' +
			'<dc:identifier id="id">hostile</dc:identifier><dc:title>Hostile</dc:title>' +
			'<dc:language>en</dc:language></metadata><manifest>' +
			'<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>' +
			`${items.join('')}</manifest><spine>` +
			`${HOSTILE_TYPES.map((_, i) => `<itemref idref="c${i}"/>`).join('')}</spine></package>`,
		'nav.xhtml':
			`<html xmlns="${XHTML}" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>n</title></head>` +
			'<body><nav epub:type="toc"><ol>' +
			HOSTILE_TYPES.map((_, i) => `<li><a href="c${i}.xhtml">Chapter ${i}</a></li>`).join('') +
			'</ol></nav></body></html>',
		...Object.fromEntries(HOSTILE_TYPES.map((_, i) => [`c${i}.xhtml`, page(`chapter ${i}`, MAP)]))
	};
	return zipStored(
		Object.entries(files).map(([name, text]) => ({ name, data: Buffer.from(text, 'utf8') }))
	);
}

/** The same as an old Kindle book (MOBI 6: one record of text, stored as it is). */
export function hostileMobi(): Buffer {
	const u32 = (...numbers: number[]) => {
		const out = Buffer.alloc(4 * numbers.length);
		numbers.forEach((n, i) => out.writeUInt32BE(n, 4 * i));
		return out;
	};
	const u16 = (...numbers: number[]) => {
		const out = Buffer.alloc(2 * numbers.length);
		numbers.forEach((n, i) => out.writeUInt16BE(n, 2 * i));
		return out;
	};
	const title = Buffer.from('Hostile');
	const text = Buffer.from(
		`<html><head></head><body>${tricks('mobi').replaceAll('/>', '>')}</body></html>`
	);
	const mobi = Buffer.alloc(232, 0xff);
	Buffer.concat([
		Buffer.from('MOBI'),
		u32(232, 2, 65001, 1234, 6),
		Buffer.alloc(40, 0xff),
		u32(2, 16 + 232, title.length),
		Buffer.from([0, 0, 0, 9]),
		u32(0, 0, 6, 2),
		Buffer.alloc(20)
	]).copy(mobi);
	mobi.writeUInt32BE(0, 224); // nothing extra after the text
	const first = Buffer.concat([
		u16(1, 0),
		u32(text.length),
		u16(1, 4096, 0, 0),
		mobi,
		title,
		Buffer.alloc(2)
	]);
	const records = [first, text];
	const head = Buffer.concat([
		Buffer.concat([Buffer.from('hostile')], 32),
		Buffer.alloc(28),
		Buffer.from('BOOKMOBI'),
		u32(0, 0),
		u16(records.length)
	]);
	let at = head.length + 8 * records.length + 2;
	const index = records.map((record, i) => {
		const entry = u32(at, i);
		at += record.length;
		return entry;
	});
	return Buffer.concat([head, ...index, Buffer.alloc(2), ...records]);
}
