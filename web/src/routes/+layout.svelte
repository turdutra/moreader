<script lang="ts">
	import '../app.css';
	import { resolve } from '$app/paths';

	let { children } = $props();
</script>

<header>
	<a class="brand" href={resolve('/')}>moreader</a>
	<nav><a href={resolve('/login')}>Log in</a></nav>
</header>

<main>
	{@render children()}
</main>

<style>
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 0.75rem clamp(1rem, 4vw, 2rem);
		background: var(--surface);
		border-bottom: 1px solid var(--border);
	}

	.brand {
		font-size: 1.25rem;
		font-weight: 700;
		letter-spacing: -0.01em;
		color: var(--text);
		text-decoration: none;
	}

	nav a {
		text-decoration: none;
		font-weight: 500;
	}

	main {
		max-width: 60rem;
		margin: 0 auto;
		padding: clamp(1rem, 4vw, 2rem);
	}
</style>
