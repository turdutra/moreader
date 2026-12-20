// TODO(auth slice): the auth endpoints do not exist yet (they are not in openapi.json).
// When the server gets POST /api/v1/auth/login: run `just openapi`, then replace the body of
// `login` with a call to the generated client (`api.POST('/api/v1/auth/login', ...)`).

export interface LoginRequest {
	username: string;
	password: string;
}

export interface LoginResult {
	ok: boolean;
	message?: string;
}

/** Log in. Stub: always reports that login is not available yet. */
// eslint-disable-next-line @typescript-eslint/no-unused-vars
export async function login(_request: LoginRequest): Promise<LoginResult> {
	return { ok: false, message: 'Login is not available yet: the server has no accounts so far.' };
}
