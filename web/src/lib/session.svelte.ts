// Who is using the app: server info and the signed-in user, shared by every page.
// The layout reads this to guard routes (see `guardRedirect` in url.ts).
import {
	getMe,
	login,
	logout,
	setup,
	signOutDevices,
	type Credentials,
	type SetupDetails,
	type UserInfo
} from './api/auth';
import { setUnauthorizedHandler } from './api/client';
import { redeemInvite } from './api/invites';
import { getServerInfo, type ServerInfo } from './api/info';
import { errorMessage } from './format';

type Phase = 'loading' | 'ready' | 'error';

export const session = $state({
	phase: 'loading' as Phase,
	info: null as ServerInfo | null,
	user: null as UserInfo | null,
	error: null as string | null,
	/** The user logged out on purpose: /login then does not remember the page (`?next=`). */
	loggedOut: false
});

/** Ask the server who we are: `/info` (setup needed?) and `/auth/me` (signed in?). */
export async function loadSession(): Promise<void> {
	session.phase = 'loading';
	session.error = null;
	try {
		const [info, user] = await Promise.all([getServerInfo(), getMe()]);
		session.info = info;
		session.user = user;
		session.phase = 'ready';
	} catch (e) {
		session.error = errorMessage(e);
		session.phase = 'error';
	}
}

/** Start the app: an expired session (401 anywhere) signs the user out, and the layout redirects. */
export function startSession(): void {
	setUnauthorizedHandler(() => {
		session.user = null;
	});
	void loadSession();
}

export async function signIn(credentials: Credentials): Promise<void> {
	session.user = await login(credentials);
	session.loggedOut = false;
}

/** Create the first admin; the server signs them in. */
export async function signUp(details: SetupDetails): Promise<void> {
	session.user = await setup(details);
	session.loggedOut = false;
	if (session.info) session.info.setup_required = false;
}

/** Create an account with an invite link; the server signs it in. */
export async function signUpWithInvite(details: Credentials & { code: string }): Promise<void> {
	session.user = await redeemInvite(details);
	session.loggedOut = false;
}

export async function signOut(): Promise<void> {
	try {
		await logout();
	} catch {
		// Already signed out (401) or the server is down: the local state is cleared either way.
	}
	session.loggedOut = true;
	session.user = null;
}

/** End every session, this one included. A failure is thrown: the others may still be alive. */
export async function signOutEverywhere(): Promise<void> {
	await signOutDevices(false);
	session.loggedOut = true;
	session.user = null;
}
