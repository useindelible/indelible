import { fireEvent, render, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import EpubScrollView from '$lib/components/reader/book/EpubScrollView.svelte';
import type { BookSource } from '$lib/components/reader/book/book-source';
import {
	bookWithUnlistedChapter,
	highlight,
	setScrollMetrics,
	stubScrollViewBrowser
} from '../helpers/epub-scroll-view';

describe('EpubScrollView chapters outside the table of contents', () => {
	beforeEach(stubScrollViewBrowser);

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
	beforeEach(stubScrollViewBrowser);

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
