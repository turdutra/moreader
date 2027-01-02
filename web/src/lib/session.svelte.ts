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
import { loadAccountSettings, resetAccountSettings, settingsAhead } from './account.svelte';
import { getServerInfo, type ServerInfo } from './api/info';
import { errorMessage } from './format';

type Phase = 'loading' | 'ready' | 'error';

export const session = $state({
	phase: 'loading' as Phase,
	info: null as ServerInfo | null,
	user: null as UserInfo | null,
	error: null as string | null,
	/** The user logged out on purpose: /login then does not remember the page (`?next=`). */
	loggedOut: false,
	/** A session ended under us (401): the page to come back to then keeps no filters. */
	expired: false
});

/** Ask the server who we are: `/info` (setup needed?) and `/auth/me` (signed in?). */
export async function loadSession(): Promise<void> {
	session.phase = 'loading';
	session.error = null;
	try {
		const ahead = settingsAhead();
		const [info, user] = await Promise.all([getServerInfo(), getMe()]);
		// Before anything is drawn: the account's language and theme, and whether it is new.
		if (user) await loadAccountSettings(user.id, ahead);
		else resetAccountSettings();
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
		if (session.user) session.expired = true;
		session.user = null;
		resetAccountSettings();
	});
	void loadSession();
}

/** The account's settings first, so that the first page drawn is already right. */
async function signedIn(user: UserInfo): Promise<void> {
	await loadAccountSettings(user.id);
	session.expired = false;
	session.user = user;
}

export async function signIn(credentials: Credentials): Promise<void> {
	await signedIn(await login(credentials));
	session.loggedOut = false;
}

/** Create the first admin; the server signs them in. */
export async function signUp(details: SetupDetails): Promise<void> {
	await signedIn(await setup(details));
	session.loggedOut = false;
	if (session.info) session.info.setup_required = false;
}

/** Create an account with an invite link; the server signs it in. */
export async function signUpWithInvite(details: Credentials & { code: string }): Promise<void> {
	await signedIn(await redeemInvite(details));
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
	resetAccountSettings();
}

/** End every session, this one included. A failure is thrown: the others may still be alive. */
export async function signOutEverywhere(): Promise<void> {
	await signOutDevices(false);
	session.loggedOut = true;
	session.user = null;
	resetAccountSettings();
}
