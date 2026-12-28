export interface Box {
	left: number;
	top: number;
	right: number;
	bottom: number;
}

export interface Size {
	width: number;
	height: number;
}

export interface FloatingPosition {
	left: number;
	top: number;
}

const GAP = 8;
const MARGIN = 8;

export function placeFloating(anchor: Box, size: Size, bounds: Box): FloatingPosition {
	const minLeft = bounds.left + MARGIN;
	const maxLeft = bounds.right - MARGIN - size.width;
	const centred = (anchor.left + anchor.right) / 2 - size.width / 2;
	const left = maxLeft < minLeft ? minLeft : clamp(centred, minLeft, maxLeft);

	const minTop = bounds.top + MARGIN;
	const maxTop = bounds.bottom - MARGIN - size.height;
	const above = anchor.top - GAP - size.height;
	if (above >= minTop) return { left, top: above };

	const below = anchor.bottom + GAP;
	if (below <= maxTop) return { left, top: below };

	// The anchor fills the area; the top edge is nearest to where the selection starts.
	return { left, top: Math.max(minTop, Math.min(above, maxTop)) };
}

export function relativeTo(box: Box, origin: Box): Box {
	return {
		left: box.left - origin.left,
		top: box.top - origin.top,
		right: box.right - origin.left,
		bottom: box.bottom - origin.top
	};
}

export function visiblePart(box: Box, viewport: Size): Box {
	return {
		left: Math.max(box.left, 0),
		top: Math.max(box.top, 0),
		right: Math.min(box.right, viewport.width),
		bottom: Math.min(box.bottom, viewport.height)
	};
}

function clamp(value: number, min: number, max: number): number {
	return Math.min(Math.max(value, min), max);
}
