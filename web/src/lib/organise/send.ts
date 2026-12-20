// What to tell the reader when "Send to e-reader" fails (ADR 0014). Pure and tested.
import { ApiError } from '../api/client';

/** "Wait 5 minutes" / "Wait 2 hours" for a `Retry-After` in seconds. */
export function waitText(seconds: number | null): string {
	if (seconds === null || seconds <= 0) return 'Try again later.';
	if (seconds < 90) return `Try again in ${Math.max(1, Math.round(seconds))} seconds.`;
	const minutes = Math.round(seconds / 60);
	if (minutes < 90) return `Try again in ${minutes} minutes.`;
	const hours = Math.round(minutes / 60);
	return `Try again in ${hours} ${hours === 1 ? 'hour' : 'hours'}.`;
}

export function sendFailureMessage(error: ApiError): string {
	switch (error.status) {
		case 429:
			return `You have sent too many books today. ${waitText(error.retryAfter)}`;
		case 413:
			return 'This file is too big to send by e-mail.';
		case 400:
			return error.code === 'unsupported_format'
				? 'Only EPUB, PDF, MOBI and AZW3 files can be sent.'
				: error.message;
		case 404:
			return error.code === 'send_disabled'
				? 'This server cannot send mail.'
				: error.code === 'file_missing'
					? 'The file is not on the server any more.'
					: 'That file or e-reader no longer exists.';
		case 0:
			return error.message;
		default:
			return error.message || 'Could not send the file.';
	}
}
