import { fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import EpubScrollView from '$lib/components/reader/book/EpubScrollView.svelte';
import {
	bookWithUnlistedChapter,
	isObservingChapters,
	revealChapter,
	setScrollMetrics,
	source,
	stubScrollViewBrowser
} from '../helpers/epub-scroll-view';

describe('EpubScrollView.scrollToChapter', () => {
	beforeEach(stubScrollViewBrowser);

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

describe('EpubScrollView targets in chapters not yet loaded', () => {
	beforeEach(() => {
		stubScrollViewBrowser();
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
		await waitFor(() => expect(isObservingChapters()).toBe(true));

		async function load(index: number) {
			const chapter = rendered.container.querySelector<HTMLElement>(
				`[data-chapter-index="${index}"]`
			)!;
			revealChapter(chapter);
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
