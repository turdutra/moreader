// Copy text. `navigator.clipboard` exists only on https and localhost; moreader is often opened
// over plain http at home, so there is a fallback through a temporary text field.
export async function copyText(text: string): Promise<boolean> {
	try {
		await navigator.clipboard.writeText(text);
		return true;
	} catch {
		const field = document.createElement('textarea');
		field.value = text;
		field.setAttribute('readonly', '');
		field.className = 'visually-hidden';
		document.body.append(field);
		field.select();
		let done = false;
		try {
			done = document.execCommand('copy');
		} catch {
			// no way to copy here
		}
		field.remove();
		return done;
	}
}
