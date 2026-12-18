import { describe, expect, it } from 'vitest';

import { placeFloating, relativeTo, visiblePart, type Box } from './floating-position';

const area: Box = { left: 0, top: 0, right: 800, bottom: 600 };
const bar = { width: 240, height: 34 };

function overlaps(a: Box, b: Box): boolean {
	return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
}

function barBox(position: { left: number; top: number }): Box {
	return {
		left: position.left,
		top: position.top,
		right: position.left + bar.width,
		bottom: position.top + bar.height
	};
}

describe('placeFloating', () => {
	it('sits just above the selection, centred on it', () => {
		const selection = { left: 300, top: 200, right: 500, bottom: 222 };
		const position = placeFloating(selection, bar, area);
		expect(position).toEqual({ left: 280, top: 158, side: 'above' });
		expect(overlaps(barBox(position), selection)).toBe(false);
	});

	it('goes below the selection when there is no room above', () => {
		const selection = { left: 300, top: 20, right: 500, bottom: 42 };
		const position = placeFloating(selection, bar, area);
		expect(position.side).toBe('below');
		expect(position.top).toBe(50);
		expect(overlaps(barBox(position), selection)).toBe(false);
	});

	it('stays inside the left edge of the reading area', () => {
		const highlight = { left: 4, top: 300, right: 4, bottom: 322 };
		const position = placeFloating(highlight, bar, { ...area, left: 220 });
		expect(position.left).toBe(228);
	});

	it('stays inside the right edge of the reading area', () => {
		const highlight = { left: 790, top: 300, right: 790, bottom: 322 };
		expect(placeFloating(highlight, bar, area).left).toBe(800 - 8 - bar.width);
	});

	it('starts at the left margin when the area is narrower than the bar', () => {
		const narrow = { left: 0, top: 0, right: 200, bottom: 600 };
		const selection = { left: 150, top: 300, right: 190, bottom: 322 };
		expect(placeFloating(selection, bar, narrow).left).toBe(8);
	});

	it('stays inside the area when the selection fills it', () => {
		const selection = { left: 100, top: -400, right: 700, bottom: 900 };
		const position = placeFloating(selection, bar, area);
		expect(position.top).toBe(8);
	});
});

describe('relativeTo', () => {
	it('moves a box into a container space', () => {
		const box = { left: 300, top: 200, right: 400, bottom: 220 };
		const origin = { left: 220, top: 44, right: 1050, bottom: 800 };
		expect(relativeTo(box, origin)).toEqual({ left: 80, top: 156, right: 180, bottom: 176 });
	});
});

describe('visiblePart', () => {
	it('cuts a box down to the window', () => {
		const box = { left: 220, top: -50, right: 1200, bottom: 900 };
		expect(visiblePart(box, { width: 1050, height: 800 })).toEqual({
			left: 220,
			top: 0,
			right: 1050,
			bottom: 800
		});
	});
});
