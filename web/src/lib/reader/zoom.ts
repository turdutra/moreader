// Zoom and pan of a picture shown large. Pure. `x`/`y` move the picture from the middle of the view.

export interface View {
	scale: number;
	x: number;
	y: number;
}

export interface Size {
	width: number;
	height: number;
}

export const FIT: View = { scale: 1, x: 0, y: 0 };
export const MAX_ZOOM = 8;

/** Keep the zoom in range and the picture from being dragged out of the view. */
export function clampView(v: View, view: Size, picture: Size): View {
	const scale = Math.min(MAX_ZOOM, Math.max(1, v.scale));
	const reachX = Math.max(0, (picture.width * scale - view.width) / 2);
	const reachY = Math.max(0, (picture.height * scale - view.height) / 2);
	const clamp = (n: number, reach: number) => Math.min(reach, Math.max(-reach, n)) || 0;
	return { scale, x: clamp(v.x, reachX), y: clamp(v.y, reachY) };
}

/** Zoom by `factor` keeping the point (`px`, `py`, from the middle of the view) where it is. */
export function zoomAt(
	v: View,
	factor: number,
	px: number,
	py: number,
	view: Size,
	picture: Size
): View {
	const scale = Math.min(MAX_ZOOM, Math.max(1, v.scale * factor));
	const k = scale / v.scale;
	return clampView({ scale, x: px - (px - v.x) * k, y: py - (py - v.y) * k }, view, picture);
}
