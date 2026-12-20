import { describe, expect, it } from 'vitest';
import config from '../../vite.config.ts?raw';

// A guard against loosening `script-src` (ADR 0009). The reader shows chapters in an iframe whose
// sandbox (allow-same-origin allow-scripts on a blob: URL) is not a boundary; the CSP is. The
// same rule is checked in Rust against the built index.html and the server's own policy
// (server/crates/webui/tests/csp_guard.rs).

/** The quoted strings of `'name': [ ... ]` in the `kit.csp.directives` of vite.config.ts. */
function directive(name: string): string[] | null {
	const m = new RegExp(`['"]${name}['"]\\s*:\\s*\\[([^\\]]*)\\]`).exec(config);
	if (!m) return null;
	return Array.from(m[1].matchAll(/['"]([^'"]*)['"]/g), (x) => x[1]);
}

describe('kit.csp in vite.config.ts', () => {
	it('allows scripts from the app itself only (hashes are added at build time)', () => {
		expect(directive('script-src')).toEqual(['self']);
	});

	it('does not allow script-like sources through other directives either', () => {
		for (const name of ['script-src-elem', 'script-src-attr', 'worker-src']) {
			const tokens = directive(name);
			if (tokens) expect(tokens, name).toEqual(['self']);
		}
		const fallback = directive('default-src') ?? [];
		expect(fallback).toEqual(['self']);
	});

	it('uses hash mode, which keeps the one inline bootstrap script allowed without unsafe-inline', () => {
		expect(config).toMatch(/mode:\s*['"]hash['"]/);
		expect(config).not.toMatch(/mode:\s*['"]nonce['"]/);
	});

	it('never lists a script-loosening keyword outside style-src', () => {
		const lines = config
			.split('\n')
			.filter((l) => /unsafe-eval|unsafe-hashes|strict-dynamic|wasm-unsafe-eval/.test(l));
		expect(lines).toEqual([]);
		for (const [name, tokens] of Object.entries({
			'script-src': directive('script-src') ?? [],
			'default-src': directive('default-src') ?? []
		})) {
			expect(
				tokens.filter((t) => /unsafe|blob:|data:|\*/.test(t)),
				name
			).toEqual([]);
		}
	});
});
