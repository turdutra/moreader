// Finds user-visible text in the web client that does not go through the message catalog
// (i18n/README.md). Used by src/lib/i18n/hardcoded.test.ts and by `just i18n-check`;
// `node scripts/i18n-hardcoded.mjs [file]` lists the findings and fails when there are any. A line with `i18n-ignore` in it is skipped.
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parse } from 'svelte/compiler';
import ts from 'typescript';

const SRC = join(dirname(fileURLToPath(import.meta.url)), '..', 'src');

/** Names that are the same in every language. */
const ALLOW = new Set([
	'moreader',
	'EPUB',
	'PDF',
	'MOBI',
	'AZW3',
	'MOBI / AZW3',
	'/books',
	'XXXX-XXXX-XXXX',
	'docker logs moreader',
	'setup-code.txt',
	'Kindle',
	'Aa',
	'Arrow',
	'Wiktionary',
	', CC BY-SA.',
	'name_abc123@kindle.com',
	'FB2',
	'CBZ',
	'OPDS',
	'KOReader',
	'Open Library',
	'Google Books',
	'Hardcover',
	'Audnexus',
	'ISBN',
	'ASIN',
	'KB',
	'MB',
	'GB',
	'TB',
	'px'
]);

/** Capitalised words in code that are not shown to anybody: DOM keys, error names, HTTP. */
const CODE_WORDS = new Set([
	'Home',
	'End',
	'Enter',
	'Escape',
	'Delete',
	'Backspace',
	'Tab',
	'Space',
	'Shift',
	'Control',
	'Alt',
	'Meta',
	'ArrowUp',
	'ArrowDown',
	'ArrowLeft',
	'ArrowRight',
	'PageUp',
	'PageDown',
	'AbortError',
	'NotAllowedError',
	'PasswordException',
	'InvalidPDFException',
	'MissingPDFException',
	'UnexpectedResponseException',
	'ApiError',
	'Retry-After',
	'Range',
	'Content-Type'
]);

/** Attributes and component props whose string value is read by a person. */
const VISIBLE_ATTRS =
	/^(alt|title|placeholder|label|aria-(label|description|valuetext|placeholder|roledescription)|heading|text|description|message|summary|hint|empty|confirmLabel|cancelLabel)$/;

/** Codes, not words: a language code, a reading direction. */
const CODES = new Set(['en', 'ltr', 'rtl']);

const hasWords = (text) => /\p{L}{2,}/u.test(text);
const allowed = (text) => {
	const trimmed = text.replace(/\s+/g, ' ').trim();
	if (ALLOW.has(trimmed) || CODES.has(trimmed)) return true;
	// What is left when the names are taken out has no words of its own.
	return !hasWords([...ALLOW].reduce((rest, name) => rest.replaceAll(name, ' '), trimmed));
};
/**
 * A string in code that reads like text: a capitalised word, a capitalised phrase, or three or
 * more lowercase words. In a template (`Merged ${n}.`), one capitalised word before a value is
 * enough.
 */
const looksLikeText = (text, template = false) =>
	/^\p{Lu}\p{Ll}+…?$/u.test(text)
		? !CODE_WORDS.has(text)
		: /^\s*\p{Lu}[\p{L}'’]*[,:]? [^]*\p{L}{2,}/u.test(text) ||
			/\p{L}{2,}…$/u.test(text) ||
			/^\p{Ll}{2,}( [\p{Ll}'’-]{2,}){2,}[.!?]?$/u.test(text) ||
			(template && /^\p{Lu}\p{Ll}{2,} /u.test(text));

const TRANSLATE = new Set(['t', 'tx']);

/** Walk a TypeScript source and report literals that look like text. */
export function codeFindings(code, offsetLine = 0) {
	const file = ts.createSourceFile('x.ts', code, ts.ScriptTarget.Latest, true);
	const found = [];
	const visit = (node) => {
		if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node) || ts.isTypeNode(node)) return;
		if (ts.isCallExpression(node)) {
			const callee = node.expression.getText(file);
			if (TRANSLATE.has(callee) || /^console\./.test(callee)) return;
		}
		let text = null;
		if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) text = node.text;
		else if (ts.isTemplateExpression(node))
			text = [node.head.text, ...node.templateSpans.map((s) => s.literal.text)].join(' x ');
		if (text !== null && looksLikeText(text, ts.isTemplateExpression(node)) && !allowed(text)) {
			const line = file.getLineAndCharacterOfPosition(node.getStart(file)).line;
			found.push({ line: line + 1 + offsetLine, text });
		}
		ts.forEachChild(node, visit);
	};
	visit(file);
	return found;
}

/** The string literals an expression in the template can put on screen. */
function shownLiterals(node, out) {
	if (!node) return out;
	switch (node.type) {
		case 'Literal':
			if (typeof node.value === 'string') out.push({ start: node.start, text: node.value });
			break;
		case 'TemplateLiteral':
			out.push({ start: node.start, text: node.quasis.map((q) => q.value.cooked).join(' ') });
			node.expressions.forEach((e) => shownLiterals(e, out));
			break;
		case 'ConditionalExpression':
			shownLiterals(node.consequent, out);
			shownLiterals(node.alternate, out);
			break;
		case 'LogicalExpression':
			if (node.operator !== '&&') shownLiterals(node.left, out);
			shownLiterals(node.right, out);
			break;
		case 'BinaryExpression':
			if (node.operator === '+') {
				shownLiterals(node.left, out);
				shownLiterals(node.right, out);
			}
			break;
		case 'CallExpression':
			if (!TRANSLATE.has(node.callee?.name)) node.arguments.forEach((a) => shownLiterals(a, out));
			break;
	}
	return out;
}

export function svelteFindings(source) {
	const ast = parse(source, { modern: true });
	const lineOf = (offset) => source.slice(0, offset).split('\n').length;
	const found = [];
	const report = (start, text) => {
		if (hasWords(text) && !allowed(text))
			found.push({ line: lineOf(start), text: text.replace(/\s+/g, ' ').trim() });
	};
	const expression = (node) => {
		for (const { start, text } of shownLiterals(node, [])) report(start, text);
	};

	const walk = (node) => {
		if (!node || typeof node !== 'object') return;
		if (Array.isArray(node)) return node.forEach(walk);
		if (node.type === 'Text') return report(node.start, node.data);
		if (node.type === 'ExpressionTag' || node.type === 'HtmlTag')
			return expression(node.expression);
		if (node.type === 'Attribute') {
			if (!VISIBLE_ATTRS.test(node.name) || node.value === true) return;
			for (const part of Array.isArray(node.value) ? node.value : [node.value]) {
				if (part.type === 'Text') report(part.start, part.data);
				else expression(part.expression);
			}
			return;
		}
		// Directives, style and script blocks hold no visible text of their own.
		if (/Directive$|^StyleSheet$|^Script$/.test(node.type ?? '')) return;
		if (node.type === 'SvelteHead') return walk(node.fragment);
		for (const key of [
			'fragment',
			'nodes',
			'attributes',
			'consequent',
			'alternate',
			'body',
			'fallback',
			'pending',
			'then',
			'catch'
		])
			walk(node[key]);
	};
	walk(ast.fragment);

	for (const script of [ast.module, ast.instance]) {
		if (!script) continue;
		const { start, end } = script.content;
		found.push(...codeFindings(source.slice(start, end), lineOf(start) - 1));
	}
	return found;
}

function sources(dir, into = []) {
	for (const name of readdirSync(dir)) {
		const path = join(dir, name);
		if (statSync(path).isDirectory()) {
			if (name !== 'vendor' && name !== 'i18n') sources(path, into);
		} else if (/\.(svelte|ts)$/.test(name) && !/\.(test|spec|d)\.ts$/.test(name)) into.push(path);
	}
	return into;
}

export function findHardcoded(root = SRC) {
	return sources(root)
		.sort()
		.flatMap((path) => {
			const source = readFileSync(path, 'utf8');
			const lines = source.split('\n');
			const found = path.endsWith('.svelte') ? svelteFindings(source) : codeFindings(source);
			return found
				.filter((f) => !/i18n-ignore/.test(`${lines[f.line - 2] ?? ''}\n${lines[f.line - 1]}`))
				.sort((a, b) => a.line - b.line)
				.map((f) => ({ file: relative(root, path), ...f }));
		});
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
	const only = process.argv[2];
	for (const { file, line, text } of findHardcoded()) {
		if (only && !file.includes(only)) continue;
		console.error(`web/src/${file}:${line}: hard-coded text ${JSON.stringify(text)}`);
		process.exitCode = 1;
	}
}
