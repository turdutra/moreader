/**
 * For a text field that is saved without a button: `save` gets what was typed when the field is left,
 * and also when it goes away before the browser has said so (Escape, or a button that does not take
 * the focus). `before` is what is saved already.
 */
export function savesItself(before: string, save: (text: string) => void) {
	return (field: HTMLInputElement | HTMLTextAreaElement): (() => void) => {
		let kept = before;
		const keep = () => {
			if (field.value === kept) return;
			const text = (kept = field.value);
			// Chromium says "change" while the field is being taken away, when Svelte lets no state change.
			queueMicrotask(() => save(text));
		};
		field.addEventListener('change', keep);
		return () => {
			field.removeEventListener('change', keep);
			keep();
		};
	};
}
