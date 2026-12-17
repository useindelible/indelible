import type { Translate } from '$lib/i18n';
import type { StoredChapter, TocEntry } from './book-source';

const WORDS_PER_PAGE = 250;

/**
 * A chapter of an EPUB as the reader shows it. Contents entries only name the chapters a
 * book's table of contents points at, while the reader shows every stored chapter.
 */
export interface BookChapter {
	/** Spine index, the index `BookSource.loadPage` takes. */
	index: number;
	/**
	 * The name highlights and reading positions use for the chapter: the id of the first
	 * contents entry pointing at it, or `spine:<n>` when none does. The server and the
	 * mobile reader key chapters the same way.
	 */
	key: string;
	/** Title of the chapter's deepest contents entry; empty when the contents leave it out. */
	title: string;
	/** Anchor of that entry, where moving to the chapter lands. */
	fragment?: string;
	/** Basename of the chapter's file, the target of links between chapters. */
	spineHref?: string;
	wordCount?: number;
	startPage?: number;
}

export function spineKey(index: number): string {
	return `spine:${index}`;
}

/**
 * Every chapter in spine order. A book processed before the server stored its chapter
 * list has no `stored`, and shows only the chapters its contents point at.
 */
export function bookChapters(toc: TocEntry[], stored?: StoredChapter[]): BookChapter[] {
	const first = new Map<number, TocEntry>();
	const deepest = new Map<number, TocEntry>();
	for (const entry of toc) {
		if (!first.has(entry.index)) first.set(entry.index, entry);
		const current = deepest.get(entry.index);
		if (!current || entry.depth > current.depth) deepest.set(entry.index, entry);
	}
	const storedByIndex = new Map(stored?.map((chapter) => [chapter.index, chapter]));
	const indices = [...new Set(stored ? storedByIndex.keys() : first.keys())].sort((a, b) => a - b);

	const chapters: BookChapter[] = [];
	for (const index of indices) {
		const entry = first.get(index);
		const representative = deepest.get(index);
		const previous = chapters.at(-1);
		chapters.push({
			index,
			key: entry?.id ?? spineKey(index),
			title: representative?.title ?? storedByIndex.get(index)?.title ?? '',
			fragment: representative?.fragment,
			spineHref: entry?.spineHref ?? (storedByIndex.get(index)?.href || undefined),
			wordCount: entry?.wordCount,
			startPage: entry?.startPage ?? startPageAfter(previous)
		});
	}
	return chapters;
}

// The contents carry no word count for a chapter they leave out, so its first page is
// estimated from where the chapter before it ends.
function startPageAfter(previous: BookChapter | undefined): number {
	if (!previous) return 1;
	return (previous.startPage ?? 1) + Math.floor((previous.wordCount ?? 0) / WORDS_PER_PAGE);
}

/**
 * The chapter a saved key names: a chapter's key, the id of any contents entry within it,
 * or `spine:<n>`.
 */
export function findChapter(
	chapters: BookChapter[],
	toc: TocEntry[],
	key: string | null | undefined
): BookChapter | undefined {
	if (!key) return undefined;
	const byKey = chapters.find((chapter) => chapter.key === key);
	if (byKey) return byKey;
	const entry = toc.find((candidate) => candidate.id === key);
	const spine = entry?.index ?? spineIndexOf(key);
	return spine === undefined ? undefined : chapters.find((chapter) => chapter.index === spine);
}

function spineIndexOf(key: string): number | undefined {
	const match = /^spine:(\d+)$/.exec(key);
	return match ? Number(match[1]) : undefined;
}

/** "Ch. 2: Title", or "Chapter 2" for a chapter the contents leave untitled. */
export function chapterLabel(chapter: BookChapter, number: number, translate: Translate): string {
	return chapter.title
		? translate('reader_chapter_label', { values: { number, title: chapter.title } })
		: translate('reader_chapter_fallback', { values: { number } });
}

/** The chapter's title, or "Chapter 2" when the contents leave it untitled. */
export function chapterTitle(chapter: BookChapter, number: number, translate: Translate): string {
	return chapter.title || translate('reader_chapter_fallback', { values: { number } });
}
