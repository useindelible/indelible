import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';

import BookSidebar from '$lib/components/reader/book/BookSidebar.svelte';
import type { HighlightWithNoteResponse } from '$lib/api';
import { bookChapters } from '$lib/components/reader/book/book-chapters';
import type { BookSource } from '$lib/components/reader/book/book-source';

function source(): BookSource {
	return {
		metadata: {
			title: 'Async Rust',
			author: 'Maxwell Flitton',
			totalChapters: 1
		},
		toc: [
			{
				id: 'chapter-1',
				title: 'Chapter 1',
				depth: 1,
				index: 0
			}
		],
		async loadPage() {
			return { type: 'html', html: '', id: 'chapter-1', title: 'Chapter 1', wordCount: 0 };
		},
		destroy() {}
	};
}

describe('BookSidebar', () => {
	it('renders the thumbnail in the existing cover slot when one is available', () => {
		const { container } = render(BookSidebar, {
			props: {
				source: source(),
				chapters: [],
				currentIndex: 0,
				activeEntryId: null,
				progress: 12,
				highlights: [],
				activeTab: 'contents',
				onTabChange: vi.fn(),
				onNavigate: vi.fn(),
				onBookmarkNavigate: vi.fn(),
				thumbnailUrl: '/api/v1/assets/thumb.png'
			}
		});

		const cover = container.querySelector('.book-cover');
		const thumbnail = cover?.querySelector('img.book-cover-image');

		expect(thumbnail).toBeInstanceOf(HTMLImageElement);
		expect(thumbnail?.getAttribute('src')).toBe('/api/v1/assets/thumb.png');
		expect(cover?.querySelector('svg')).toBeNull();
	});

	it('omits text search and resets a stale search tab when text is unavailable', async () => {
		const onTabChange = vi.fn();

		render(BookSidebar, {
			props: {
				source: source(),
				chapters: [],
				currentIndex: 0,
				activeEntryId: null,
				progress: 12,
				highlights: [],
				activeTab: 'search',
				onTabChange,
				onNavigate: vi.fn(),
				onBookmarkNavigate: vi.fn(),
				textAvailable: false
			}
		});

		expect(screen.getByRole('button', { name: 'Contents' })).toBeTruthy();
		expect(screen.getByRole('button', { name: 'Bookmarks' })).toBeTruthy();
		expect(screen.queryByRole('button', { name: 'Search' })).toBeNull();
		await waitFor(() => expect(onTabChange).toHaveBeenCalledWith('contents'));
	});
});

// Spines 0, 2 and 3 are stored; spine 2 is not in the contents and spine 1 is not a chapter.
function unlistedChapterSource(): BookSource {
	const text: Record<number, string> = {
		0: '<p>Opening words.</p>',
		2: '<p>A violet harbour.</p>',
		3: '<p>Closing words.</p>'
	};
	return {
		metadata: {
			title: 'Unlisted',
			totalChapters: 3,
			chapters: [
				{ index: 0, href: 'opening.xhtml', title: 'Opening' },
				{ index: 2, href: 'interlude.xhtml', title: '' },
				{ index: 3, href: 'closing.xhtml', title: 'Closing' }
			]
		},
		toc: [
			{ id: 'opening', title: 'Opening', depth: 1, index: 0, startPage: 1, wordCount: 2 },
			{ id: 'closing', title: 'Closing', depth: 1, index: 3, startPage: 1, wordCount: 2 }
		],
		async loadPage(index) {
			return { type: 'html', html: text[index] ?? '', id: '', title: '', wordCount: 2 };
		},
		destroy() {}
	};
}

function sidebarProps(book: BookSource) {
	return {
		source: book,
		chapters: bookChapters(book.toc, book.metadata.chapters),
		currentIndex: 0,
		activeEntryId: null,
		progress: 0,
		onTabChange: vi.fn(),
		onNavigate: vi.fn(),
		onBookmarkNavigate: vi.fn()
	};
}

describe('BookSidebar with a chapter the contents leave out', () => {
	it('finds search hits in every stored chapter and opens the one hit', async () => {
		const props = { ...sidebarProps(unlistedChapterSource()), highlights: [] };
		render(BookSidebar, { props: { ...props, activeTab: 'search' } });

		await fireEvent.input(screen.getByPlaceholderText('Search in book…'), {
			target: { value: 'closing' }
		});
		const closing = await screen.findByText('Ch. 3 · Page 1', {}, { timeout: 2000 });
		await fireEvent.input(screen.getByPlaceholderText('Search in book…'), {
			target: { value: 'violet' }
		});
		await fireEvent.click(await screen.findByText('Ch. 2 · Page 1', {}, { timeout: 2000 }));

		expect(closing).toBeTruthy();
		expect(props.onNavigate).toHaveBeenCalledWith(2);
	});

	it('names and opens a bookmark in that chapter', async () => {
		const bookmark: HighlightWithNoteResponse = {
			id: 'hl_bookmark',
			document_id: 'doc_1',
			color: 'bookmark',
			text_content: 'Bookmark',
			locator: { type: 'epub', chapter: 'spine:2', start_offset: 4, end_offset: 5 },
			note: null,
			tags: [],
			created_at: '2026-12-17T00:00:00Z',
			updated_at: '2026-12-17T00:00:00Z'
		};
		const props = { ...sidebarProps(unlistedChapterSource()), highlights: [bookmark] };
		render(BookSidebar, { props: { ...props, activeTab: 'bookmarks' } });

		await fireEvent.click(screen.getByText('Chapter 2'));

		expect(props.onBookmarkNavigate).toHaveBeenCalledWith('spine:2', 4);
	});
});
