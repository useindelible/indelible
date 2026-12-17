import { describe, expect, it, vi } from 'vitest';

import {
	buildTextIndex,
	readText,
	resolveTextAnchor
} from '../../../../../shared/highlight-source';
import readerTextCases from '../../../../../shared/fixtures/reader-text.json';
import { sanitizeReaderHtml } from '$lib/utils/sanitize-html';
import {
	applyHighlights,
	getSelectionOffsets,
	getTotalTextLength,
	resolveHighlightRanges
} from './highlight-utils';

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

function highlightText(body: HTMLElement, text: string, id = 'h') {
	const start = body.textContent!.indexOf(text);
	applyHighlights(body, [
		{ id, color: 'yellow', startOffset: start, endOffset: start + text.length }
	]);
	return Array.from(body.querySelectorAll(`mark[data-highlight-id="${id}"]`));
}

describe('applyHighlights whitespace', () => {
	it('leaves the whitespace between two blocks unmarked', () => {
		const body = container('<p>First para ends.</p>\n  <p>Second para starts.</p>');
		const marks = highlightText(body, 'ends.\n  Second');
		expect(marks.map((mark) => mark.textContent)).toEqual(['ends.', 'Second']);
		expect(body.childNodes[1]!.nodeType).toBe(Node.TEXT_NODE);
	});

	it('leaves the whitespace at the edges of a list item unmarked', () => {
		const body = container('<ul><li>\n<p>One.</p>\n</li><li>Two.</li></ul>');
		const marks = highlightText(body, 'One.\n');
		expect(marks.map((mark) => mark.textContent)).toEqual(['One.']);
	});

	it('leaves the whitespace after a line break unmarked', () => {
		const body = container('<p><em>one</em><br>\n<em>two</em></p>');
		const marks = highlightText(body, 'one\ntwo');
		expect(marks.map((mark) => mark.textContent)).toEqual(['one', 'two']);
	});

	it('marks the space between two inline elements', () => {
		const body = container('<p><em>one</em> <strong>two</strong></p>');
		const marks = highlightText(body, 'one two');
		expect(marks.map((mark) => mark.textContent)).toEqual(['one', ' ', 'two']);
	});

	it('marks a space wrapped in its own inline element', () => {
		const body = container('<p>one<span> </span>two</p>');
		const marks = highlightText(body, 'one two');
		expect(marks.map((mark) => mark.textContent).join('')).toBe('one two');
	});

	it('marks whitespace that preformatted text keeps', () => {
		const body = container('<pre><code>one</code>\n<code>two</code></pre>');
		const marks = highlightText(body, 'one\ntwo');
		expect(marks.map((mark) => mark.textContent).join('')).toBe('one\ntwo');
	});

	it('keeps offsets counted over every text node', () => {
		const body = container('<p>Alpha ends.</p>\n<p>Beta starts. Gamma.</p>');
		const length = getTotalTextLength(body);
		highlightText(body, 'ends.\nBeta', 'a');
		expect(getTotalTextLength(body)).toBe(length);
		const { ranges } = resolveHighlightRanges(body, [
			{
				id: 'b',
				color: 'blue',
				text_content: 'Gamma',
				locator: {
					start_offset: body.textContent!.indexOf('Gamma'),
					end_offset: body.textContent!.indexOf('Gamma') + 5
				}
			}
		]);
		expect(ranges[0]).toMatchObject({ startOffset: length - 'Gamma.'.length });
	});
});

// Whitespace that only separates blocks is not drawn, so the marks skip it.
const DRAWN_TEXT: Record<string, string> = { 'ends.\n  Second para': 'ends.Second para' };

// The server places quoted highlights by these cases too, so a highlight it stores is
// drawn where the server meant it. `stored` is the text a selection reads, with a line
// break or tab where blocks part words; a highlight stored before breaks were read has
// the words run together instead, and both are drawn.
describe('reader text shared with the server', () => {
	for (const readerCase of readerTextCases) {
		it(readerCase.name, () => {
			const body = container(sanitizeReaderHtml(readerCase.html));
			const index = buildTextIndex(body, () => true);
			expect(index.text).toBe(readerCase.text);

			for (const [n, { start, end, stored }] of readerCase.passages.entries()) {
				const shown = index.text.slice(start, end);
				expect(readText(index, start, end).replace(/\t/g, '\n')).toBe(stored.replace(/\t/g, '\n'));
				for (const text of [stored, shown]) {
					const placed = { kind: 'placed', start, end };
					const at = { text, hint: { start, end } };
					expect(resolveTextAnchor(index.text, at, index.breaks)).toEqual({
						...placed,
						via: 'hint'
					});
					expect(resolveTextAnchor(index.text, { text }, index.breaks)).toEqual({
						...placed,
						via: 'search'
					});
				}
				const id = `h${n}`;
				const { ranges } = resolveHighlightRanges(body, [
					{ id, color: 'yellow', text_content: stored, locator: null }
				]);
				applyHighlights(body, ranges);
				const marked = Array.from(body.querySelectorAll(`mark[data-highlight-id="${id}"]`))
					.map((mark) => mark.textContent)
					.join('');
				expect(marked).toBe(DRAWN_TEXT[shown] ?? shown);
			}
		});
	}
});

describe('block edges', () => {
	it('part words in comparison but not in the text', () => {
		const el = container('<p>It is now</p><p>here we are, nowhere else.</p>');
		const index = buildTextIndex(el, () => true);
		expect(index.text).toBe('It is nowhere we are, nowhere else.');
		const find = (text: string) => resolveTextAnchor(index.text, { text }, index.breaks);
		expect(find('now here we')).toMatchObject({ kind: 'placed', start: 6, end: 16 });
		expect(find('nowhere else')).toMatchObject({ kind: 'placed', start: 22, end: 34 });
		expect(find('now here else')).toEqual({ kind: 'missing' });
	});

	it('give selection context a line break', () => {
		const el = container('<ul><li>Nets are checked.</li><li>Hulls are scraped.</li></ul>');
		const [first, second] = Array.from(el.querySelectorAll('li'), (li) => li.firstChild as Text);
		const select = (node: Text, start: number, end: number) => {
			const range = document.createRange();
			range.setStart(node, start);
			range.setEnd(node, end);
			window.getSelection()!.removeAllRanges();
			window.getSelection()!.addRange(range);
			return getSelectionOffsets(el);
		};
		expect(select(second!, 10, 17)).toMatchObject({
			text: 'scraped',
			prefix: 'Nets are checked.\nHulls are'
		});
		expect(select(first!, 0, 4)).toMatchObject({
			text: 'Nets',
			suffix: 'are checked.\nHulls are scraped.'
		});
	});
});
