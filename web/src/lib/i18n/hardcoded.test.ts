// No user-visible text outside the catalog (i18n/README.md): neither in the web client nor in the
// Android code (the same check as `just i18n-check`).
import { describe, expect, it } from 'vitest';
import { codeFindings, findHardcoded, svelteFindings } from '../../../scripts/i18n-hardcoded.mjs';
import { hardcodedKotlin, reportAndroid } from '../../../../scripts/i18n.mjs';

describe('hard-coded text', () => {
	it('is nowhere in the web client', () => {
		const found = findHardcoded().map((f) => `${f.file}:${f.line}: ${JSON.stringify(f.text)}`);
		expect(found).toEqual([]);
	});

	it('is nowhere in the Android code', () => {
		expect(reportAndroid()).toEqual([]);
	});

	it('is found in text nodes, attributes, expressions and code', () => {
		const source = `<script lang="ts">
	const label = 'Save the book';
	const quiet = 'aria-live';
	const key = event.key === 'Escape';
</script>
<p title="Some help">Hello there</p>
<img alt={\`Cover of \${title}\`} src={url} />
<button class="btn primary" aria-label={open ? 'Close menu' : t('common.close')}>{t('common.ok')}</button>
<Menu label="Book menu" />
<span>moreader · EPUB</span>
<!-- i18n-ignore -->`;
		expect(
			svelteFindings(source)
				.map((f) => f.text)
				.sort()
		).toEqual(['Book menu', 'Close menu', 'Cover of', 'Hello there', 'Save the book', 'Some help']);
		expect(codeFindings("throw new Error('This file is broken.');")).toHaveLength(1);
		expect(codeFindings("console.warn('Cannot do that here'); t('common.ok');")).toEqual([]);
		// A sentence built around values, and a phrase that does not start with a capital.
		expect(codeFindings('const a = `Merged ${n} ${word}.`;')).toHaveLength(1);
		expect(codeFindings("const b = 'group of look-alikes';")).toHaveLength(1);
		expect(codeFindings('const c = `${w}px`; const d = `btn ${kind}`;')).toEqual([]);
	});

	it('is found in Kotlin that shows a literal', () => {
		const source = [
			'Text("Nothing here yet")',
			'Icon(icon, contentDescription = "Close the dialog")',
			'Text("$name · $size")',
			'Text("ISBN $isbn")',
			'Text(stringResource(R.string.ok)) // Text("a comment")'
		].join('\n');
		expect(hardcodedKotlin(source).map((f) => f.line)).toEqual([1, 2]);

		// In a screen's code a sentence counts wherever it goes, except into an error for the log.
		const screen = [
			'val status = "Waiting for the server"',
			'throw IOException("The server answered nothing")',
			'Log.w(TAG, "Could not do it")'
		].join('\n');
		expect(hardcodedKotlin(screen, 'app/ui/Screen.kt').map((f) => f.line)).toEqual([1]);
		expect(hardcodedKotlin(screen, 'app/data/Repository.kt')).toEqual([]);
	});
});
