import { readFileSync } from 'node:fs';
import { render, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { HighlightWithNoteResponse } from '$lib/api';
import type { BookSource, PDFPageProxy } from '$lib/components/reader/book/book-source';

const mocks = vi.hoisted(() => ({
	renderCanvas: vi.fn(() => ({ promise: Promise.resolve(), cancel: vi.fn() })),
	applyThemeRemap: vi.fn(),
	renderPdfTextLayer: vi.fn(async () => ({ hasText: true, cancel: vi.fn() }))
}));

vi.mock('$lib/components/reader/book/pdf/pdf-canvas-renderer', () => ({
	computeScale: () => ({ cssScale: 1, dpr: 1 }),
	renderCanvas: (...args: unknown[]) => mocks.renderCanvas(...args)
}));
vi.mock('$lib/components/reader/book/pdf/pdf-text-layer', () => ({
	renderPdfTextLayer: (...args: unknown[]) => mocks.renderPdfTextLayer(...args)
}));
vi.mock('$lib/components/reader/book/pdf/pdf-dark-mode', () => ({
	applyThemeRemap: (...args: unknown[]) => mocks.applyThemeRemap(...args)
}));
import PdfScrollView from '$lib/components/reader/book/PdfScrollView.svelte';
import { getReaderPreferences } from '$lib/stores/reader-preferences.svelte';

const readerPreferences = getReaderPreferences();
import { captureSelectionRects } from '$lib/components/reader/book/pdf/pdf-highlight-overlay';

// Vitest does not load component CSS, so the stylesheet is read as text.
const textLayerCss = readFileSync('src/lib/components/reader/book/pdf/pdf-text-layer.css', 'utf8');

let intersectionCallback: IntersectionObserverCallback;

class StubIntersectionObserver implements IntersectionObserver {
	readonly root = null;
	readonly rootMargin = '';
	readonly thresholds = [];
	disconnect = vi.fn();
	observe = vi.fn();
	takeRecords = vi.fn(() => []);
	unobserve = vi.fn();

	constructor(callback: IntersectionObserverCallback) {
		intersectionCallback = callback;
	}
}

function source(): BookSource {
	const page = {
		getViewport: () => ({ width: 612, height: 792 })
	} as PDFPageProxy;
	return {
		metadata: { title: 'Target PDF', totalChapters: 1 },
		toc: [],
		loadPage: vi.fn(async () => ({ type: 'pdf' as const, page, width: 612, height: 792 })),
		destroy: vi.fn()
	};
}

function targetHighlight(id = 'hl_target', y = 0.2): HighlightWithNoteResponse {
	return {
		id,
		document_id: 'doc_1',
		color: 'yellow',
		text_content: 'Target passage',
		locator: {
			type: 'pdf',
			page: 1,
			x: 0.1,
			y,
			width: 0.3,
			height: 0.1,
			text_snapshot: 'Target passage'
		},
		note: null,
		tags: [],
		created_at: '2026-08-12T00:00:00Z',
		updated_at: '2026-08-12T00:00:00Z'
	};
}

describe('PdfScrollView highlight targets', () => {
	beforeEach(() => {
		vi.stubGlobal('IntersectionObserver', StubIntersectionObserver);
		Element.prototype.scrollIntoView = vi.fn();
		mocks.renderCanvas.mockClear();
		mocks.renderPdfTextLayer.mockClear();
		mocks.applyThemeRemap.mockClear();
		readerPreferences.theme = 'light';
	});

	it('scrolls to the exact target overlay once after the page renders', async () => {
		const pdfSource = source();
		const highlight = targetHighlight();
		const rendered = render(PdfScrollView, {
			props: {
				source: pdfSource,
				highlights: [highlight],
				targetHighlightId: highlight.id
			}
		});

		await waitFor(() => expect(intersectionCallback).toBeTypeOf('function'));
		const page = rendered.container.querySelector<HTMLElement>('[data-pdf-page="1"]')!;
		intersectionCallback(
			[{ isIntersecting: true, target: page } as IntersectionObserverEntry],
			{} as IntersectionObserver
		);

		await waitFor(() => {
			const overlay = rendered.container.querySelector<HTMLElement>(
				'[data-highlight-id="hl_target"]'
			);
			expect(overlay).toBeTruthy();
			expect(overlay!.scrollIntoView).toHaveBeenCalledOnce();
		});

		await rendered.rerender({
			source: pdfSource,
			highlights: [{ ...highlight }],
			targetHighlightId: highlight.id
		});

		expect(Element.prototype.scrollIntoView).toHaveBeenCalledOnce();
	});

	it('scrolls once to each new target on an already-rendered page', async () => {
		const first = targetHighlight('hl_first', 0.2);
		const second = targetHighlight('hl_second', 0.6);
		const pdfSource = source();
		const highlights = [first, second];
		const rendered = render(PdfScrollView, {
			props: {
				source: pdfSource,
				highlights,
				targetHighlightId: first.id
			}
		});

		await waitFor(() => expect(intersectionCallback).toBeTypeOf('function'));
		const page = rendered.container.querySelector<HTMLElement>('[data-pdf-page="1"]')!;
		intersectionCallback(
			[{ isIntersecting: true, target: page } as IntersectionObserverEntry],
			{} as IntersectionObserver
		);
		await waitFor(() => expect(Element.prototype.scrollIntoView).toHaveBeenCalledOnce());

		await rendered.rerender({
			source: pdfSource,
			highlights,
			targetHighlightId: second.id
		});

		await waitFor(() => expect(Element.prototype.scrollIntoView).toHaveBeenCalledTimes(2));
		const secondOverlay = rendered.container.querySelector<HTMLElement>(
			'[data-highlight-id="hl_second"]'
		);
		expect(vi.mocked(Element.prototype.scrollIntoView).mock.contexts[1]).toBe(secondOverlay);
		expect(Element.prototype.scrollIntoView).toHaveBeenLastCalledWith({
			behavior: 'smooth',
			block: 'center'
		});

		await rendered.rerender({
			source: pdfSource,
			highlights: [{ ...first }, { ...second }],
			targetHighlightId: second.id
		});
		expect(Element.prototype.scrollIntoView).toHaveBeenCalledTimes(2);
	});
});

describe('PDF pages with a /Rotate', () => {
	function textLayer(rotation: string): HTMLElement {
		const layer = document.createElement('div');
		layer.className = 'textLayer';
		layer.dataset.mainRotation = rotation;
		return layer;
	}

	it.each([
		['90', 'rotate(90deg) translateY(-100%)'],
		['180', 'rotate(180deg) translate(-100%, -100%)'],
		['270', 'rotate(270deg) translateX(-100%)']
	])('turns the text layer of a page rotated %s with its canvas', (rotation, transform) => {
		const style = document.createElement('style');
		style.textContent = textLayerCss;
		document.head.append(style);
		const layer = textLayer(rotation);
		const upright = textLayer('0');
		document.body.append(layer, upright);

		expect(getComputedStyle(layer).transform).toBe(transform);
		expect(getComputedStyle(upright).transform).toBe('');

		style.remove();
		layer.remove();
		upright.remove();
	});

	it.each([
		['90', 'columns'],
		['270', 'columns'],
		['0', 'rows'],
		['180', 'rows']
	])('keeps the lines of a selection on a page rotated %s apart', (rotation, lines) => {
		const page = document.createElement('div');
		const layer = textLayer(rotation);
		const first = document.createElement('span');
		first.textContent = 'silver river';
		const second = document.createElement('span');
		second.textContent = 'distant mountain';
		layer.append(first, second);
		page.append(layer);
		document.body.append(page);
		vi.spyOn(page, 'getBoundingClientRect').mockReturnValue(new DOMRect(0, 0, 400, 400));
		// Two lines of text, drawn side by side down the page on a sideways page and one
		// above the other on an upright or upside-down one.
		const drawn =
			lines === 'columns'
				? [new DOMRect(100, 40, 20, 200), new DOMRect(124, 40, 20, 160)]
				: [new DOMRect(40, 100, 200, 20), new DOMRect(40, 124, 160, 20)];
		const range = document.createRange();
		range.setStart(first.firstChild!, 0);
		range.setEnd(second.firstChild!, 7);
		range.getClientRects = () => drawn as unknown as DOMRectList;
		const selection = window.getSelection()!;
		selection.removeAllRanges();
		selection.addRange(range);
		vi.spyOn(selection, 'getRangeAt').mockReturnValue(range);

		const captured = captureSelectionRects(layer, page);

		expect(captured?.rects).toEqual(
			drawn.map((rect) => ({
				x: rect.x / 400,
				y: rect.y / 400,
				width: rect.width / 400,
				height: rect.height / 400
			}))
		);
		page.remove();
	});
});

describe('PdfScrollView theme changes', () => {
	beforeEach(() => {
		vi.stubGlobal('IntersectionObserver', StubIntersectionObserver);
		Element.prototype.scrollIntoView = vi.fn();
		mocks.renderCanvas.mockClear();
		mocks.renderPdfTextLayer.mockClear();
		mocks.applyThemeRemap.mockClear();
		readerPreferences.theme = 'light';
	});

	async function renderVisiblePage() {
		const rendered = render(PdfScrollView, {
			props: { source: source(), highlights: [targetHighlight('hl_kept')] }
		});
		await waitFor(() => expect(intersectionCallback).toBeTypeOf('function'));
		const page = rendered.container.querySelector<HTMLElement>('[data-pdf-page="1"]')!;
		intersectionCallback(
			[{ isIntersecting: true, target: page } as IntersectionObserverEntry],
			{} as IntersectionObserver
		);
		await waitFor(() => expect(mocks.applyThemeRemap).toHaveBeenCalledOnce());
		return rendered;
	}

	it('redraws the visible page in the new theme, keeping its place, text and highlights', async () => {
		const rendered = await renderVisiblePage();
		const scroller = rendered.container.querySelector<HTMLElement>('.pdf-scroll-container')!;
		scroller.scrollTop = 120;

		readerPreferences.theme = 'dark';

		await waitFor(() =>
			expect(mocks.applyThemeRemap).toHaveBeenLastCalledWith(expect.anything(), 'dark')
		);
		expect(mocks.renderCanvas).toHaveBeenCalledTimes(2);
		expect(mocks.renderPdfTextLayer).toHaveBeenCalledTimes(2);
		expect(rendered.container.querySelector('[data-highlight-id="hl_kept"]')).not.toBeNull();
		expect(scroller.scrollTop).toBe(120);
	});

	it('drops a redraw that a later theme change overtakes', async () => {
		await renderVisiblePage();
		const overtaken = { promise: new Promise<void>(() => {}), cancel: vi.fn() };
		mocks.renderCanvas.mockReturnValueOnce(overtaken);

		readerPreferences.theme = 'sepia';
		await waitFor(() => expect(mocks.renderCanvas).toHaveBeenCalledTimes(2));
		readerPreferences.theme = 'dark';

		await waitFor(() =>
			expect(mocks.applyThemeRemap).toHaveBeenLastCalledWith(expect.anything(), 'dark')
		);
		expect(overtaken.cancel).toHaveBeenCalledOnce();
		expect(mocks.applyThemeRemap).not.toHaveBeenCalledWith(expect.anything(), 'sepia');
	});
});
