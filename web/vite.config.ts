import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

// The dev server proxies the API to a locally running `just dev` server.
const server = 'http://127.0.0.1:8080';

export default defineConfig({
	plugins: [
		sveltekit({
			// Static SPA: every unknown path falls back to index.html (no SSR, ADR 0001).
			adapter: adapter({ pages: 'build', assets: 'build', fallback: 'index.html', strict: false }),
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
					'style-src': ['self', 'unsafe-inline'],
					'script-src': ['self'],
					'object-src': ['none'],
					'base-uri': ['self']
				}
			}
		})
	],
	server: {
		proxy: {
			'/api': server,
			'/healthz': server
		}
	},
	test: {
		include: ['src/**/*.{test,spec}.ts'],
		environment: 'node'
	}
});
