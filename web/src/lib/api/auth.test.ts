import { expect, it } from 'vitest';
import { login } from './auth';

it('login is a stub that reports it is unavailable', async () => {
	const result = await login({ username: 'a', password: 'b' });
	expect(result.ok).toBe(false);
	expect(result.message).toMatch(/not available/);
});
