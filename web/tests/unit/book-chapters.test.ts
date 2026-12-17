import { describe, expect, it } from 'vitest';

import { bookChapters, findChapter } from '$lib/components/reader/book/book-chapters';
import type { StoredChapter, TocEntry } from '$lib/components/reader/book/book-source';

function entry(id: string, depth: number, index: number, fragment?: string): TocEntry {
	return { id, title: id, depth, index, fragment };
}

function stored(index: number, href: string, title = ''): StoredChapter {
	return { index, href, title };
}

describe('bookChapters', () => {
	it('keeps distinct spines when one entry is nested', () => {
		const toc = [entry('opening', 1, 0), entry('signal', 2, 1, 'signal'), entry('closing', 1, 2)];

		expect(bookChapters(toc).map((c) => [c.index, c.key, c.title, c.fragment])).toEqual([
			[0, 'opening', 'opening', undefined],
			[1, 'signal', 'signal', 'signal'],
			[2, 'closing', 'closing', undefined]
		]);
	});

	it('titles a shared spine by its deepest entry and keys it by its first', () => {
		const chapters = bookChapters([entry('part', 1, 0), entry('chapter', 2, 0, 'chapter')]);

		expect(chapters).toHaveLength(1);
		expect(chapters[0]).toMatchObject({ key: 'part', title: 'chapter', fragment: 'chapter' });
	});

	it('keeps the first equal-depth entry for a shared spine', () => {
		const chapters = bookChapters([entry('first', 2, 0, 'first'), entry('second', 2, 0, 'second')]);

		expect(chapters.map((c) => [c.key, c.title])).toEqual([['first', 'first']]);
	});

	it('sorts chapters by spine index', () => {
		const toc = [entry('third', 1, 2), entry('first', 1, 0), entry('second', 1, 1)];

		expect(bookChapters(toc).map((c) => c.key)).toEqual(['first', 'second', 'third']);
	});

	it('shows every stored chapter, keying one the contents leave out by its spine place', () => {
		const toc = [
			{ ...entry('opening', 1, 0), wordCount: 600, startPage: 1, spineHref: 'opening.xhtml' },
			{ ...entry('closing', 1, 2), wordCount: 500, startPage: 5, spineHref: 'closing.xhtml' }
		];
		const chapters = bookChapters(toc, [
			stored(0, 'opening.xhtml', 'opening'),
			stored(1, 'interlude.xhtml'),
			stored(2, 'closing.xhtml', 'closing')
		]);

		expect(chapters.map((c) => [c.index, c.key, c.title, c.spineHref])).toEqual([
			[0, 'opening', 'opening', 'opening.xhtml'],
			[1, 'spine:1', '', 'interlude.xhtml'],
			[2, 'closing', 'closing', 'closing.xhtml']
		]);
		expect(chapters[1]?.startPage).toBe(3);
	});

	it('shows only the contents chapters of a book without a stored list', () => {
		const toc = [entry('opening', 1, 0), entry('closing', 1, 2)];

		expect(bookChapters(toc).map((c) => c.index)).toEqual([0, 2]);
		expect(bookChapters(toc, undefined).map((c) => c.index)).toEqual([0, 2]);
	});
});

describe('findChapter', () => {
	const toc = [entry('opening', 1, 0), entry('opening-part', 2, 0, 'part'), entry('closing', 1, 2)];
	const chapters = bookChapters(toc, [stored(0, 'a'), stored(1, 'b'), stored(2, 'c')]);

	it('resolves a chapter key, another entry of the chapter and a spine key', () => {
		expect(findChapter(chapters, toc, 'opening')?.index).toBe(0);
		expect(findChapter(chapters, toc, 'opening-part')?.index).toBe(0);
		expect(findChapter(chapters, toc, 'spine:1')?.index).toBe(1);
		expect(findChapter(chapters, toc, 'spine:2')?.key).toBe('closing');
	});

	it('finds nothing for an unknown or empty key', () => {
		expect(findChapter(chapters, toc, 'deleted')).toBeUndefined();
		expect(findChapter(chapters, toc, 'spine:9')).toBeUndefined();
		expect(findChapter(chapters, toc, null)).toBeUndefined();
	});
});
