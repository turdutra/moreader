// A temporary password an admin can read out or send: 16 characters without look-alikes, in
// groups of four (about 79 bits). `getRandomValues` also works over plain HTTP.

const ALPHABET = 'abcdefghjkmnpqrstuvwxyz23456789';
/** Bytes from here on would favour the first letters of the alphabet: they are drawn again. */
const LIMIT = 256 - (256 % ALPHABET.length);

type Fill = (bytes: Uint8Array<ArrayBuffer>) => unknown;

export function temporaryPassword(fill: Fill = (bytes) => crypto.getRandomValues(bytes)): string {
	const chars: string[] = [];
	const bytes = new Uint8Array(32);
	while (chars.length < 16) {
		fill(bytes);
		for (const byte of bytes) {
			if (byte < LIMIT && chars.length < 16) chars.push(ALPHABET[byte % ALPHABET.length]);
		}
	}
	return [0, 4, 8, 12].map((i) => chars.slice(i, i + 4).join('')).join('-');
}
