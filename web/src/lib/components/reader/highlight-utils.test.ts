import { describe, expect, it, vi } from 'vitest';

import { buildTextIndex, resolveTextAnchor } from '../../../../../shared/highlight-source';
import readerTextCases from '../../../../../shared/fixtures/reader-text.json';
import { sanitizeReaderHtml } from '$lib/utils/sanitize-html';
import { applyHighlights, getSelectionOffsets, resolveHighlightRanges } from './highlight-utils';

function container(html: string): HTMLElement {
	const el = document.createElement('div');
	el.innerHTML = html;
	document.body.appendChild(el);
	return el;
}

describe('resolveHighlightRanges', () => {
	it('keeps a locator whose text still matches', () => {
		const el = container('<p>Hello brave world.</p>');
		const { ranges, unplaced } = resolveHighlightRanges(el, [
			{
				id: 'h1',
				color: 'yellow',
				text_content: 'brave',
				locator: { start_offset: 6, end_offset: 11 }
			}
		]);
		expect(ranges[0]).toMatchObject({ id: 'h1', startOffset: 6, endOffset: 11 });
		expect(unplaced).toBe(0);
	});

	it('falls back to text search when the locator is null', () => {
		const el = container('<p>Later edited in a final form.<sup>40</sup> French theorist.</p>');
		const { ranges } = resolveHighlightRanges(el, [
			{ id: 'h2', color: 'yellow', text_content: 'edited in a final form.[35]', locator: null }
		]);
		const range = ranges[0]!;
		expect(el.textContent!.slice(range.startOffset, range.endOffset)).toBe(
			'edited in a final form.40'
		);
	});

	it('falls back when the locator points at different text', () => {
		const el = container('<p>Alpha target. Beta target.</p>');
		const { ranges } = resolveHighlightRanges(el, [
			{
				id: 'h3',
				color: 'yellow',
				text_content: 'Beta target',
				locator: { start_offset: 0, end_offset: 11 }
			}
		]);
		expect(ranges[0]!.startOffset).toBe('Alpha target. '.length);
	});

	it('counts an unhinted repeat as unplaced and logs the stage', () => {
		const debug = vi.spyOn(console, 'debug').mockImplementation(() => {});
		const el = container('<p>Alpha target. Beta target.</p>');
		const result = resolveHighlightRanges(el, [
			{ id: 'h4', color: 'yellow', text_content: 'target', locator: null }
		]);
		expect(result).toEqual({ ranges: [], unplaced: 1 });
		expect(debug).toHaveBeenCalledWith('[reader] highlight not placed', {
			id: 'h4',
			stage: 'ambiguous'
		});
		debug.mockRestore();
	});
});

describe('getSelectionOffsets', () => {
	it('returns trimmed context around the selection', () => {
		const el = container('<p>Before words. The quote here. After words.</p>');
		const textNode = el.querySelector('p')!.firstChild as Text;
		const start = el.textContent!.indexOf('The quote');
		const range = document.createRange();
		range.setStart(textNode, start);
		range.setEnd(textNode, start + 'The quote here.'.length);
		const selection = window.getSelection()!;
		selection.removeAllRanges();
		selection.addRange(range);

		const offsets = getSelectionOffsets(el);

		expect(offsets).toMatchObject({
			text: 'The quote here.',
			startOffset: start,
			prefix: 'Before words.',
			suffix: 'After words.'
		});
	});
});

// The server places quoted highlights by these cases too, so a highlight it stores is
// drawn where the server meant it.
describe('reader text shared with the server', () => {
	for (const readerCase of readerTextCases) {
		it(readerCase.name, () => {
			const body = container(sanitizeReaderHtml(readerCase.html));
			const text = buildTextIndex(body, () => true).text;
			expect(text).toBe(readerCase.text);

			for (const [index, { start, end }] of readerCase.passages.entries()) {
				const stored = text.slice(start, end);
				expect(resolveTextAnchor(text, { text: stored, hint: { start, end } })).toEqual({
					kind: 'placed',
					start,
					end,
					via: 'hint'
				});
				const id = `h${index}`;
				const { ranges } = resolveHighlightRanges(body, [
					{
						id,
						color: 'yellow',
						text_content: stored,
						locator: { start_offset: start, end_offset: end }
					}
				]);
				applyHighlights(body, ranges);
				const marked = Array.from(body.querySelectorAll(`mark[data-highlight-id="${id}"]`))
					.map((mark) => mark.textContent)
					.join('');
				expect(marked).toBe(stored);
			}
		});
	}
});
