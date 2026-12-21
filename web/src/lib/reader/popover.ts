// Where the selection popup goes: under the selection, else over it, else at the roomier side.
// Pure.

export interface Box {
	left: number;
	top: number;
	width: number;
	height: number;
}

export interface Placement {
	left: number;
	/** Set one of the two: the popup grows away from the selection. */
	top?: number;
	bottom?: number;
	maxHeight: number;
}

const GAP = 10;
const EDGE = 8;
const WANTED = 260;

export function placePopover(
	anchor: Box,
	stage: { width: number; height: number },
	width: number
): Placement {
	const left = Math.max(
		EDGE,
		Math.min(anchor.left + anchor.width / 2 - width / 2, stage.width - width - EDGE)
	);
	const below = stage.height - (anchor.top + anchor.height) - GAP - EDGE;
	const above = anchor.top - GAP - EDGE;
	if (below >= WANTED || below >= above) {
		const top = Math.min(anchor.top + anchor.height + GAP, stage.height - 120);
		return { left, top: Math.max(EDGE, top), maxHeight: Math.max(112, stage.height - top - EDGE) };
	}
	const bottom = stage.height - anchor.top + GAP;
	return {
		left,
		bottom: Math.min(bottom, stage.height - 120),
		maxHeight: Math.max(112, above)
	};
}
