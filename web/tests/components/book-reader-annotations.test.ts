import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import {
	BookReader,
	createdBookmark,
	item,
	mocks,
	resetBookReaderMocks,
	source
} from '../helpers/book-reader';

beforeEach(resetBookReaderMocks);

describe('BookReader annotation failures', () => {
	it('keeps failed bookmarks out of local state and clears the server error after a later success', async () => {
		mocks.createHighlight
			.mockResolvedValueOnce({
				data: undefined,
				error: { detail: 'Canonical annotation source is not ready.' }
			})
			.mockResolvedValueOnce({ data: createdBookmark(), error: undefined });

		render(BookReader, { props: { item: item(), assets: [], highlights: [] } });
		const addBookmark = await screen.findByRole('button', { name: 'Add bookmark' });

		await fireEvent.click(addBookmark);
		expect(mocks.createHighlight).toHaveBeenNthCalledWith(
			1,
			expect.objectContaining({
				body: expect.objectContaining({
					color: 'bookmark',
					locator: expect.objectContaining({ start_offset: 0, end_offset: 1 })
				})
			})
		);
		expect((await screen.findByRole('alert')).textContent).toContain(
			'Canonical annotation source is not ready.'
		);
		await fireEvent.click(screen.getByRole('button', { name: 'Bookmarks' }));
		expect(screen.getByText('No bookmarks yet')).toBeTruthy();

		await fireEvent.click(addBookmark);
		await waitFor(() => expect(screen.queryByRole('alert')).toBeNull());
		expect(await screen.findByText('Bookmark')).toBeTruthy();
	});

	it('shows a stable fallback when the annotation request throws', async () => {
		mocks.createHighlight.mockRejectedValueOnce(new TypeError('Failed to fetch'));

		render(BookReader, { props: { item: item(), assets: [], highlights: [] } });
		await fireEvent.click(await screen.findByRole('button', { name: 'Add bookmark' }));

		expect((await screen.findByRole('alert')).textContent).toContain(
			'Could not save annotation. Please try again.'
		);
	});
});

describe('BookReader position in the chapter on screen', () => {
	it('bookmarks the text at the reading position and counts pages through the chapter', async () => {
		const passage = 'The keeper counts seven gulls at dawn.';
		mocks.chapterText.mockReturnValue('a'.repeat(200) + passage + 'b'.repeat(162));
		mocks.createEpubSource.mockResolvedValue({
			...source(),
			metadata: { title: 'Long chapter', totalChapters: 1, estimatedPages: 9 },
			toc: [
				{ id: 'chapter-1', title: 'Chapter 1', depth: 1, index: 0, wordCount: 1000, startPage: 1 }
			]
		});
		mocks.createHighlight.mockResolvedValueOnce({ data: createdBookmark(), error: undefined });
		const savedItem = { ...item(), chapter_locator: 'chapter-1', chapter_offset: 200 };

		render(BookReader, { props: { item: savedItem, assets: [], highlights: [] } });

		expect(await screen.findByText('Page 3 of 9')).toBeTruthy();
		await fireEvent.click(screen.getByRole('button', { name: 'Add bookmark' }));
		expect(mocks.createHighlight).toHaveBeenCalledWith(
			expect.objectContaining({
				body: expect.objectContaining({
					text_content: passage + 'b'.repeat(112),
					locator: expect.objectContaining({ chapter: 'chapter-1', start_offset: 200 })
				})
			})
		);
	});
});
