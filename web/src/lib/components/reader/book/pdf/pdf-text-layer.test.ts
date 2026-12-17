import { describe, expect, it, vi } from 'vitest';
import type { PDFPageProxy } from 'pdfjs-dist/types/src/display/api';
import type { PageViewport } from 'pdfjs-dist/types/src/display/display_utils';

vi.mock('pdfjs-dist', () => ({
	TextLayer: class {
		textContentItemsStr = ['words'];
		render = vi.fn(async () => undefined);
		cancel = vi.fn();
	}
}));

import { renderPdfTextLayer } from './pdf-text-layer';

describe('renderPdfTextLayer', () => {
	it('keeps the container findable by its own class for the next render', async () => {
		const container = document.createElement('div');
		container.className = 'pdf-text-container';
		const page = { getTextContent: vi.fn(async () => ({ items: [], styles: {} })) };

		await renderPdfTextLayer(page as unknown as PDFPageProxy, container, {} as PageViewport);

		expect(container.classList.contains('textLayer')).toBe(true);
		expect(container.classList.contains('pdf-text-container')).toBe(true);
	});
});
