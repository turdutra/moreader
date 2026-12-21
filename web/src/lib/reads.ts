import { ApiError } from './api/client';
import { errorMessage } from './format';

/** What went wrong with a read, in words (the one conflict the server has a code for). */
export function readError(error: unknown): string {
	return error instanceof ApiError && error.code === 'open_read_exists'
		? 'You already have this book on your list or in progress. Finish or remove that read first.'
		: errorMessage(error);
}
