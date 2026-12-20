// How many works wait in the Inbox: the badge in the admin menu. Shared by the layout and the
// pages that change it.
import { getInboxCount } from './api/metadata';

export const inbox = $state({ count: 0 });

/** Ask the server how many works need review. A failure keeps the old number. */
export async function refreshInboxCount(): Promise<void> {
	try {
		inbox.count = await getInboxCount();
	} catch {
		// The badge is a convenience: the pages show their own errors.
	}
}
