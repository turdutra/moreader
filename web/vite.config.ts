import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

// The dev server proxies the API to a locally running `just dev` server.
const server = 'http://127.0.0.1:8080';

export default defineConfig({
	plugins: [
		sveltekit({
			// Static SPA: every unknown path falls back to index.html (no SSR, ADR 0001).
			adapter: adapter({ pages: 'build', assets: 'build', fallback: 'index.html', strict: false })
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
