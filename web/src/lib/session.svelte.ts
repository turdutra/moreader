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
import { ApiError, setTakenHandler, setUnauthorizedHandler } from './api/client';
import { redeemInvite } from './api/invites';
import {
	loadAccountSettings,
	resetAccountSettings,
	settingsAhead,
	takenOver
} from './account.svelte';
import { safeStorage } from './dictionary/language';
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

/** Somebody signed out here, and the server could not be told: their session is still alive. */
const SIGN_OUT_KEY = 'moreader.account.signOut';

function oweSignOut(yes: boolean): void {
	try {
		if (yes) safeStorage()?.setItem(SIGN_OUT_KEY, '1');
		else safeStorage()?.removeItem(SIGN_OUT_KEY);
	} catch {
		// Private mode: the session ends with the browser's.
	}
}

/** Tell the server that the session is over; one that is gone already is as good. */
async function endSession(): Promise<void> {
	try {
		await logout();
	} catch (e) {
		if (!(e instanceof ApiError && e.status === 401)) throw e;
	}
	oweSignOut(false);
}

/** Ask the server who we are: `/info` (setup needed?) and `/auth/me` (signed in?). */
export async function loadSession(): Promise<void> {
	session.phase = 'loading';
	session.error = null;
	try {
		// Before anything of theirs is shown to whoever opens the page now.
		if (safeStorage()?.getItem(SIGN_OUT_KEY)) await endSession();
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

/**
 * Start the app: an expired session (401 anywhere) signs the user out, and the layout redirects. When
 * somebody else signs in, in another tab, this page starts again as theirs.
 */
export function startSession(): void {
	let reloading = false;
	const taken = () => {
		if (!takenOver()) return false;
		if (!reloading) location.reload();
		reloading = true;
		return true;
	};
	setTakenHandler(taken);
	window.addEventListener('storage', () => void taken());
	// A page from the browser's cache has missed it.
	window.addEventListener('pageshow', () => void taken());
	setUnauthorizedHandler(() => {
		if (session.user) session.expired = true;
		session.user = null;
		resetAccountSettings();
	});
	void loadSession();
}

/** The account's settings first, so that the first page drawn is already right. */
async function signedIn(user: UserInfo): Promise<void> {
	oweSignOut(false);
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

/** What is to be finished while there still is a session: the place in an audiobook. */
const farewells: (() => Promise<unknown>)[] = [];
const FAREWELL_MS = 3000;

export function beforeSignOut(finish: () => Promise<unknown>): void {
	farewells.push(finish);
}

async function farewell(): Promise<void> {
	const all = Promise.allSettled(farewells.map((finish) => finish()));
	await Promise.race([all, new Promise((done) => setTimeout(done, FAREWELL_MS))]);
}

export async function signOut(): Promise<void> {
	await farewell();
	try {
		await endSession();
	} catch {
		// The server is away: what is here is cleared all the same, and the session ends at the next start.
		oweSignOut(true);
	}
	session.loggedOut = true;
	session.user = null;
	resetAccountSettings();
}

/** End every session, this one included. A failure is thrown: the others may still be alive. */
export async function signOutEverywhere(): Promise<void> {
	await farewell();
	await signOutDevices(false);
	session.loggedOut = true;
	session.user = null;
	resetAccountSettings();
}
