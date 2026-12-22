// The clipping dialogs on screen. A reader's shortcuts are off while there is one, also when the
// focus has fallen out of it.
let open = 0;

export const clippingDialogOpen = (): boolean => open > 0;

/** For `onMount`: counts the dialog until the returned cleanup runs. */
export function holdClippingDialog(): () => void {
	open += 1;
	return () => {
		open -= 1;
	};
}

/**
 * A client id for a clipping (a version 4 UUID), so that sending it again makes no second one.
 * `crypto.randomUUID` is missing on a server reached over plain HTTP.
 */
export function clippingId(): string {
	const bytes = crypto.getRandomValues(new Uint8Array(16));
	bytes[6] = (bytes[6]! & 0x0f) | 0x40;
	bytes[8] = (bytes[8]! & 0x3f) | 0x80;
	const hex = Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
	return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}
