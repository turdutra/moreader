import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

// The dev server proxies the API to a locally running `just dev` server.
const server = 'http://127.0.0.1:8080';

export default defineConfig({
	plugins: [
		sveltekit({
			// Static SPA: every unknown path falls back to index.html (no SSR, ADR 0001).
			// `precompress`: a .br and a .gz copy of what shrinks, which the server sends as they are.
			adapter: adapter({
				pages: 'build',
				assets: 'build',
				fallback: 'index.html',
				strict: false,
				precompress: true
			}),
			// Content-Security-Policy (ADR 0009). The static build has one inline bootstrap
			// <script>; mode 'hash' allows exactly that script by hash, so script-src needs no
			// 'unsafe-inline'. adapter-static writes the policy into index.html as a <meta> tag
			// (the `webui` crate then does not add its own header). `frame-ancestors` is ignored in
			// a <meta> tag: the server sends X-Frame-Options for that.
			csp: {
				mode: 'hash',
				directives: {
					'default-src': ['self'],
					'img-src': ['self', 'data:', 'blob:'],
					'media-src': ['self', 'blob:'],
					// The EPUB reader (ADR 0009, note of 2026-12-20): each chapter is a blob: iframe
					// that loads its fonts and style sheets from blob: URLs. Scripts stay 'self' only.
					'frame-src': ['blob:'],
					'font-src': ['self', 'data:', 'blob:'],
					'style-src': ['self', 'unsafe-inline', 'blob:'],
					'script-src': ['self'],
					'object-src': ['none'],
					'base-uri': ['self']
				}
			}
		})
	],
	environments: {
		client: {
			build: {
				rolldownOptions: {
					output: {
						codeSplitting: {
							groups: [
								// SvelteKit's start script hands over the version and the paths before anything
								// that reads them runs (its client/entry.js): what it needs stays out of the file below.
								{
									name: 'start',
									test: /kit[\\/]src[\\/]runtime[\\/]client[\\/]payload\.js|vite[\\/]preload-helper/,
									priority: 1
								},
								// What nearly every page needs comes as one file instead of some forty small
								// ones, of which a browser asks for six at a time over HTTP/1.1.
								{ name: 'app', minShareCount: 8 }
							]
						}
					}
				}
			}
		}
	},
	server: {
		proxy: {
			'/api': server,
			'/healthz': server
		}
	},
	test: {
		include: ['src/**/*.{test,spec}.ts'],
		environment: 'node',
		setupFiles: ['src/test-setup.ts'],
		// theme.test.ts reads the token and font style sheets as text (`?raw`); by default vitest
		// turns every .css import into an empty string.
		css: { include: [/src\/styles\//] }
	}
});
