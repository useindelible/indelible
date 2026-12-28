import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { render } from '@testing-library/svelte';

import HighlightContextMenu from '$lib/components/reader/HighlightContextMenu.svelte';
import HighlightFloatingToolbar from '$lib/components/reader/HighlightFloatingToolbar.svelte';
import { HIGHLIGHT_COLORS } from '$lib/components/reader/highlight-toolbar-model';

const BAR = { width: 300, height: 34 };
const noop = () => {};
const sizeProps = ['offsetWidth', 'offsetHeight'] as const;
const originals = sizeProps.map((prop) =>
	Object.getOwnPropertyDescriptor(HTMLElement.prototype, prop)
);

// jsdom lays nothing out, so every element reports the size a real bar has.
beforeEach(() => {
	Object.defineProperty(HTMLElement.prototype, 'offsetWidth', {
		configurable: true,
		get: () => BAR.width
	});
	Object.defineProperty(HTMLElement.prototype, 'offsetHeight', {
		configurable: true,
		get: () => BAR.height
	});
});

afterEach(() => {
	sizeProps.forEach((prop, index) => {
		const original = originals[index];
		if (original) Object.defineProperty(HTMLElement.prototype, prop, original);
	});
});

function box(element: HTMLElement) {
	const left = parseFloat(element.style.left);
	const top = parseFloat(element.style.top);
	return { left, top, right: left + BAR.width, bottom: top + BAR.height };
}

describe('selection toolbar', () => {
	function renderToolbar(anchor: { left: number; top: number; right: number; bottom: number }) {
		const { container } = render(HighlightFloatingToolbar, {
			props: {
				anchor,
				bounds: { left: 0, top: 0, right: 830, bottom: 760 },
				colors: HIGHLIGHT_COLORS,
				showTagAction: true,
				onColorClick: noop,
				onCopy: noop,
				onTag: noop
			}
		});
		return container.querySelector<HTMLElement>('.highlight-toolbar')!;
	}

	it('sits above the selected line instead of on it', () => {
		const selection = { left: 300, top: 200, right: 420, bottom: 223 };
		const bar = box(renderToolbar(selection));
		expect(bar.bottom).toBeLessThanOrEqual(selection.top);
		expect(bar.left).toBe(210);
	});

	it('drops below a selection at the top of the reading area', () => {
		const selection = { left: 300, top: 12, right: 420, bottom: 35 };
		const bar = box(renderToolbar(selection));
		expect(bar.top).toBeGreaterThanOrEqual(selection.bottom);
	});

	it('stays inside a phone-width reading area', () => {
		const { container } = render(HighlightFloatingToolbar, {
			props: {
				anchor: { left: 350, top: 300, right: 380, bottom: 323 },
				bounds: { left: 0, top: 0, right: 390, bottom: 760 },
				colors: HIGHLIGHT_COLORS,
				showTagAction: true,
				onColorClick: noop,
				onCopy: noop,
				onTag: noop
			}
		});
		const bar = box(container.querySelector<HTMLElement>('.highlight-toolbar')!);
		expect(bar.left).toBeGreaterThanOrEqual(8);
		expect(bar.right).toBeLessThanOrEqual(390 - 8);
	});
});

describe('highlight hover menu', () => {
	it('stays clear of the sidebar next to the reading area', () => {
		const { container } = render(HighlightContextMenu, {
			props: {
				anchor: { left: 232, top: 300, right: 232, bottom: 323 },
				bounds: { left: 220, top: 46, right: 1050, bottom: 800 },
				colors: HIGHLIGHT_COLORS,
				activeColor: 'yellow',
				hasTags: false,
				onColorChange: noop,
				onCopy: noop,
				onTag: noop,
				onDelete: noop,
				onMouseEnter: noop,
				onMouseLeave: noop
			}
		});
		const menu = container.querySelector<HTMLElement>('.highlight-context-menu')!;
		const bar = box(menu);
		expect(bar.left).toBeGreaterThanOrEqual(220);
		expect(bar.bottom).toBeLessThanOrEqual(300);
		expect(menu.style.transform).toBe('');
	});
});
