import { fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import EpubScrollView from '$lib/components/reader/book/EpubScrollView.svelte';
import type { BookSource } from '$lib/components/reader/book/book-source';
import type { HighlightWithNoteResponse } from '$lib/api';

class StubIntersectionObserver implements IntersectionObserver {
	readonly root = null;
	readonly rootMargin = '';
	readonly thresholds = [];
	disconnect = vi.fn();
	observe = vi.fn();
	takeRecords = vi.fn(() => []);
	unobserve = vi.fn();

	constructor(callback?: IntersectionObserverCallback) {
		if (callback) intersectionCallback = callback;
	}
}

let intersectionCallback: IntersectionObserverCallback | undefined;

function source(): BookSource {
	return {
		metadata: { title: 'Short book', totalChapters: 2 },
		toc: [
			{ id: 'chapter-0', title: 'Chapter 1', depth: 1, index: 0, chapterId: 'chapter-0' },
			{ id: 'chapter-1', title: 'Chapter 2', depth: 1, index: 1, chapterId: 'spine-1' },
			{
				id: 'chapter-1-section',
				title: 'Chapter 2 section',
				depth: 2,
				index: 1,
				chapterId: 'spine-1',
				fragment: 'section'
			}
		],
		loadPage: vi.fn(async (index) => ({
			type: 'html' as const,
			html: index === 1 ? '<h2 id="section">Section</h2>' : '<p>Opening</p>',
			title: `Chapter ${index + 1}`
		})),
		destroy: vi.fn()
	};
}

function setScrollMetrics(element: HTMLElement, scrollHeight: number, clientHeight: number) {
	Object.defineProperties(element, {
		scrollHeight: { configurable: true, value: scrollHeight },
		clientHeight: { configurable: true, value: clientHeight }
	});
}

describe('EpubScrollView.scrollToChapter', () => {
	beforeEach(() => {
		vi.stubGlobal('IntersectionObserver', StubIntersectionObserver);
		vi.stubGlobal('CSS', { escape: (value: string) => value });
		Element.prototype.scrollIntoView = vi.fn();
	});

	it('makes an explicit fragment target authoritative when the book has no overflow', () => {
		const onChapterChange = vi.fn();
		const onActiveEntryChange = vi.fn();
		const onProgress = vi.fn();
		const rendered = render(EpubScrollView, {
			props: {
				source: source(),
				highlights: [],
				onChapterChange,
				onActiveEntryChange,
				onProgress
			}
		});
		const scrollContainer =
			rendered.container.querySelector<HTMLElement>('.epub-scroll-container')!;
		setScrollMetrics(scrollContainer, 400, 800);
		const wrappers = rendered.container.querySelectorAll<HTMLElement>('[data-chapter-index]');
		vi.spyOn(scrollContainer, 'getBoundingClientRect').mockReturnValue({ top: 0 } as DOMRect);
		vi.spyOn(wrappers[0], 'getBoundingClientRect').mockReturnValue({ top: 0 } as DOMRect);
		vi.spyOn(wrappers[1], 'getBoundingClientRect').mockReturnValue({ top: 200 } as DOMRect);
		Element.prototype.scrollIntoView = vi.fn(() => {
			scrollContainer.dispatchEvent(new Event('scroll'));
		});

		rendered.component.scrollToChapter(1, 0, 'section');

		expect(onChapterChange).toHaveBeenCalledOnce();
		expect(onChapterChange).toHaveBeenCalledWith(1, 'chapter-1');
		expect(onActiveEntryChange).toHaveBeenCalledOnce();
		expect(onActiveEntryChange).toHaveBeenCalledWith('chapter-1-section');
		expect(onProgress).toHaveBeenCalledOnce();
		expect(onProgress).toHaveBeenCalledWith(100, 1, 0);
	});

	it('preserves the requested character offset when the book has no overflow', () => {
		const onActiveEntryChange = vi.fn();
		const onProgress = vi.fn();
		const rendered = render(EpubScrollView, {
			props: {
				source: source(),
				highlights: [],
				onActiveEntryChange,
				onProgress
			}
		});
		const scrollContainer =
			rendered.container.querySelector<HTMLElement>('.epub-scroll-container')!;
		setScrollMetrics(scrollContainer, 800, 800);

		rendered.component.scrollToChapter(1, 37);

		expect(onActiveEntryChange).toHaveBeenCalledWith('chapter-1');
		expect(onProgress).toHaveBeenCalledWith(100, 1, 37);
	});

	it('emits the stable chapter id from scroll geometry when the book overflows', async () => {
		const onChapterChange = vi.fn();
		const onActiveEntryChange = vi.fn();
		const onProgress = vi.fn();
		const rendered = render(EpubScrollView, {
			props: {
				source: source(),
				highlights: [],
				onChapterChange,
				onActiveEntryChange,
				onProgress
			}
		});
		const scrollContainer =
			rendered.container.querySelector<HTMLElement>('.epub-scroll-container')!;
		setScrollMetrics(scrollContainer, 1200, 800);
		const wrappers = rendered.container.querySelectorAll<HTMLElement>('[data-chapter-index]');
		vi.spyOn(scrollContainer, 'getBoundingClientRect').mockReturnValue({
			top: 0
		} as DOMRect);
		vi.spyOn(wrappers[0], 'getBoundingClientRect').mockReturnValue({ top: -200 } as DOMRect);
		vi.spyOn(wrappers[1], 'getBoundingClientRect').mockReturnValue({ top: 0 } as DOMRect);

		rendered.component.scrollToChapter(1, 0, 'section');

		expect(onChapterChange).not.toHaveBeenCalled();
		expect(onActiveEntryChange).not.toHaveBeenCalled();
		expect(onProgress).not.toHaveBeenCalled();

		await fireEvent.scroll(scrollContainer);

		expect(onChapterChange).toHaveBeenCalledWith(1, 'chapter-1');
		expect(onProgress).toHaveBeenCalledWith(0, 1, 0);
	});
});

function bookWithUnlistedChapter(): BookSource {
	const html: Record<number, string> = {
		0: '<p>Opening words. Read the <a href="../Text/interlude.xhtml#quiet">interlude</a>.</p>',
		1: '<p>Before the harbour.</p><p id="quiet">The quiet harbour sleeps.</p>',
		2: '<p>Closing words.</p>'
	};
	return {
		metadata: {
			title: 'Unlisted chapter',
			totalChapters: 3,
			chapters: [
				{ index: 0, href: 'opening.xhtml', title: 'Opening' },
				{ index: 1, href: 'interlude.xhtml', title: '' },
				{ index: 2, href: 'closing.xhtml', title: 'Closing' }
			]
		},
		toc: [
			{ id: 'opening', title: 'Opening', depth: 1, index: 0, spineHref: 'opening.xhtml' },
			{ id: 'closing', title: 'Closing', depth: 1, index: 2, spineHref: 'closing.xhtml' }
		],
		loadPage: vi.fn(async (index: number) => ({
			type: 'html' as const,
			html: html[index] ?? '',
			title: index === 1 ? '' : index === 0 ? 'Opening' : 'Closing'
		})),
		destroy: vi.fn()
	};
}

function highlight(chapter: string, start: number, end: number): HighlightWithNoteResponse {
	return {
		id: 'hl_quiet',
		document_id: 'doc_1',
		color: 'green',
		text_content: 'quiet harbour',
		locator: { type: 'epub', chapter, start_offset: start, end_offset: end },
		note: null,
		tags: [],
		created_at: '2026-12-17T00:00:00Z',
		updated_at: '2026-12-17T00:00:00Z'
	};
}

describe('EpubScrollView chapters outside the table of contents', () => {
	beforeEach(() => {
		vi.stubGlobal('IntersectionObserver', StubIntersectionObserver);
		vi.stubGlobal('CSS', { escape: (value: string) => value });
		vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => {
			callback(0);
			return 0;
		});
		Element.prototype.scrollIntoView = vi.fn();
	});

	it('renders every stored chapter in spine order, keyed like the server keys it', () => {
		const rendered = render(EpubScrollView, {
			props: { source: bookWithUnlistedChapter(), highlights: [] }
		});

		const wrappers = rendered.container.querySelectorAll<HTMLElement>('[data-chapter-index]');
		expect([...wrappers].map((w) => [w.dataset.chapterIndex, w.dataset.chapterId])).toEqual([
			['0', 'opening'],
			['1', 'spine:1'],
			['2', 'closing']
		]);
	});

	it('opens at an unlisted chapter and draws its highlight under a fallback title', async () => {
		const rendered = render(EpubScrollView, {
			props: {
				source: bookWithUnlistedChapter(),
				highlights: [highlight('spine:1', 23, 36)],
				initialChapterIndex: 1
			}
		});

		const chapter = rendered.container.querySelector<HTMLElement>('[data-chapter-index="1"]')!;
		await waitFor(() => expect(chapter.querySelector('mark')?.textContent).toBe('quiet harbour'));
		expect(chapter.querySelector('.chapter-title')?.textContent).toBe('Chapter 2');
	});

	it('follows a link into an unlisted chapter', async () => {
		const onChapterChange = vi.fn();
		const rendered = render(EpubScrollView, {
			props: { source: bookWithUnlistedChapter(), highlights: [], onChapterChange }
		});
		const scrollContainer =
			rendered.container.querySelector<HTMLElement>('.epub-scroll-container')!;
		setScrollMetrics(scrollContainer, 800, 800);
		const body = rendered.container.querySelector<HTMLElement>(
			'[data-chapter-index="0"] .book-body'
		)!;
		body.innerHTML = '<a href="../Text/interlude.xhtml#quiet">interlude</a>';

		await fireEvent.click(body.querySelector('a')!);

		expect(onChapterChange).toHaveBeenCalledWith(1, 'spine:1');
	});
});

describe('EpubScrollView chapter text', () => {
	beforeEach(() => {
		vi.stubGlobal('IntersectionObserver', StubIntersectionObserver);
		vi.stubGlobal('CSS', { escape: (value: string) => value });
		vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => {
			callback(0);
			return 0;
		});
		Element.prototype.scrollIntoView = vi.fn();
	});

	it('keeps prose that mentions font-family, so later highlights stay on their words', async () => {
		const prose = '<p style="font-family: Georgia">Set font-family: Georgia; then reload.</p>';
		const book: BookSource = {
			metadata: { title: 'Fonts', totalChapters: 2 },
			toc: [
				{ id: 'intro', title: 'Intro', depth: 1, index: 0 },
				{ id: 'fonts', title: 'Fonts', depth: 1, index: 1 }
			],
			loadPage: vi.fn(async () => ({
				type: 'html' as const,
				html: `${prose}<p>The seven gulls.</p>`,
				title: 'Fonts'
			})),
			destroy: vi.fn()
		};
		const start = 'Set font-family: Georgia; then reload.The '.length;
		const rendered = render(EpubScrollView, {
			props: {
				source: book,
				highlights: [
					{
						...highlight('fonts', start, start + 'seven gulls'.length),
						text_content: 'seven gulls'
					}
				],
				initialChapterIndex: 1
			}
		});

		const chapter = rendered.container.querySelector<HTMLElement>('[data-chapter-index="1"]')!;
		await waitFor(() => expect(chapter.querySelector('mark')?.textContent).toBe('seven gulls'));
		expect(chapter.querySelector('.book-body')?.textContent).toContain(
			'Set font-family: Georgia; then reload.'
		);
		expect(chapter.querySelector('.book-body p')?.getAttribute('style')).toBeNull();
	});

	it('places a highlight by its text when its stored offset is stale', async () => {
		const rendered = render(EpubScrollView, {
			props: {
				source: bookWithUnlistedChapter(),
				highlights: [
					{ ...highlight('spine:1', 23, 36), id: 'hl_stale', text_content: 'harbour sleeps' },
					{ ...highlight('spine:1', 0, 6), id: 'hl_bookmark', color: 'bookmark' },
					{ ...highlight('spine:1', 0, 6), id: 'hl_unplaced', locator: null }
				],
				initialChapterIndex: 1
			}
		});

		const chapter = rendered.container.querySelector<HTMLElement>('[data-chapter-index="1"]')!;
		await waitFor(() => expect(chapter.querySelector('mark')).not.toBeNull());
		expect([...chapter.querySelectorAll('mark')].map((mark) => mark.textContent)).toEqual([
			'harbour sleeps'
		]);
	});
});

describe('EpubScrollView targets in chapters not yet loaded', () => {
	beforeEach(() => {
		intersectionCallback = undefined;
		vi.stubGlobal('IntersectionObserver', StubIntersectionObserver);
		vi.stubGlobal('CSS', { escape: (value: string) => value });
		vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => {
			callback(0);
			return 0;
		});
		Element.prototype.scrollIntoView = vi.fn();
		Range.prototype.getBoundingClientRect = () => new DOMRect(0, 300, 0, 20);
	});

	afterEach(() => {
		Reflect.deleteProperty(Range.prototype, 'getBoundingClientRect');
	});

	async function openBook() {
		const rendered = render(EpubScrollView, {
			props: { source: bookWithUnlistedChapter(), highlights: [] }
		});
		const scroller = rendered.container.querySelector<HTMLElement>('.epub-scroll-container')!;
		setScrollMetrics(scroller, 4000, 800);
		scroller.scrollTo = vi.fn() as typeof scroller.scrollTo;
		await waitFor(() => expect(intersectionCallback).toBeTypeOf('function'));

		async function load(index: number) {
			const chapter = rendered.container.querySelector<HTMLElement>(
				`[data-chapter-index="${index}"]`
			)!;
			intersectionCallback!(
				[{ isIntersecting: true, target: chapter } as unknown as IntersectionObserverEntry],
				{} as IntersectionObserver
			);
			await waitFor(() => expect(chapter.querySelector('.book-body')?.textContent).not.toBe(''));
		}

		return { scrollToChapter: rendered.component.scrollToChapter, scroller, load };
	}

	it('goes to the bookmarked place once the chapter has loaded', async () => {
		const book = await openBook();

		book.scrollToChapter(1, 23);
		expect(book.scroller.scrollTo).not.toHaveBeenCalled();
		await book.load(1);

		expect(book.scroller.scrollTo).toHaveBeenCalledOnce();
	});

	it('forgets the bookmarked place once the reader goes elsewhere', async () => {
		const book = await openBook();

		book.scrollToChapter(1, 23);
		book.scrollToChapter(2);
		await book.load(1);

		expect(book.scroller.scrollTo).not.toHaveBeenCalled();
	});

	it('forgets the bookmarked place once the reader scrolls by hand', async () => {
		const book = await openBook();

		book.scrollToChapter(1, 23);
		await fireEvent.wheel(book.scroller);
		await book.load(1);

		expect(book.scroller.scrollTo).not.toHaveBeenCalled();
	});

	it('looks for a link target only in its own chapter', async () => {
		const book = await openBook();

		book.scrollToChapter(2, 0, 'quiet');
		await book.load(1);

		const anchor = book.scroller.querySelector('#quiet');
		expect(vi.mocked(Element.prototype.scrollIntoView).mock.contexts).not.toContain(anchor);
	});
});
