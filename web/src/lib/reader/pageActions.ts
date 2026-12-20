// What a key press or a tap on the page asks the reader to do. Pure.

export type PageAction = 'prev' | 'next' | 'toggle-chrome';

/** The key presses the reader answers, from the host page or from inside a chapter. */
export function actionForKey(key: string, rtl: boolean): PageAction | null {
	switch (key) {
		case 'ArrowRight':
		case 'PageDown':
		case ' ':
			return rtl && key === 'ArrowRight' ? 'prev' : 'next';
		case 'ArrowLeft':
		case 'PageUp':
			return rtl ? 'next' : 'prev';
		default:
			return null;
	}
}

/** Where a tap landed: the outer quarters turn pages, the middle half shows or hides the bars. */
export function actionForTap(x: number, width: number, rtl: boolean): PageAction {
	if (width <= 0) return 'toggle-chrome';
	const f = x / width;
	if (f < 0.25) return rtl ? 'next' : 'prev';
	if (f > 0.75) return rtl ? 'prev' : 'next';
	return 'toggle-chrome';
}
