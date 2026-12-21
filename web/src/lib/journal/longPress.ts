// Holding a finger (or the mouse button) still on a page: how "Save region" starts.

const HOLD_MS = 500;
const SLOP_PX = 10;

export interface LongPressOptions {
	/** Return false to leave this press alone (it starts on text, say). */
	when?: (event: PointerEvent) => boolean;
	onhold: (event: PointerEvent) => void;
}

/** A Svelte attachment: `{@attach longPress({ onhold })}`. */
export function longPress(options: LongPressOptions) {
	return (node: Element) => {
		let timer: ReturnType<typeof setTimeout> | undefined;
		let start: { x: number; y: number } | null = null;
		let touch = false;
		const cancel = () => {
			clearTimeout(timer);
			start = null;
		};
		const down = (event: Event) => {
			const e = event as PointerEvent;
			cancel();
			touch = e.pointerType === 'touch';
			if (!e.isPrimary || e.button !== 0 || options.when?.(e) === false) return;
			start = { x: e.clientX, y: e.clientY };
			timer = setTimeout(() => {
				start = null;
				options.onhold(e);
			}, HOLD_MS);
		};
		const move = (event: Event) => {
			const e = event as PointerEvent;
			if (start && Math.hypot(e.clientX - start.x, e.clientY - start.y) > SLOP_PX) cancel();
		};
		// The browser's own long-press menu would cover the crop frame.
		const menu = (event: Event) => {
			if (touch) event.preventDefault();
		};
		const events: [string, (e: Event) => void][] = [
			['pointerdown', down],
			['pointermove', move],
			['pointerup', cancel],
			['pointercancel', cancel],
			['pointerleave', cancel],
			['contextmenu', menu]
		];
		for (const [name, handler] of events) node.addEventListener(name, handler);
		return () => {
			cancel();
			for (const [name, handler] of events) node.removeEventListener(name, handler);
		};
	};
}
