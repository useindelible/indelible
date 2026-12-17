import { fireEvent, render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import {
	BookReader,
	item,
	mixedDepthSource,
	mocks,
	pdfAsset,
	pdfItem,
	resetBookReaderMocks,
	source,
	targetHighlight,
	unlistedChapterSource
} from '../helpers/book-reader';

beforeEach(resetBookReaderMocks);

describe('BookReader source lifecycle', () => {
	it('keeps the open EPUB when the same document is refreshed', async () => {
		const rendered = render(BookReader, {
			props: { item: item(), assets: [], highlights: [] }
		});
		expect(
			await screen.findByText('Ch. 1: Chapter 1', { selector: '.toolbar-chapter' })
		).toBeTruthy();

		await rendered.rerender({
			item: { ...item(), progress_percent: 12 },
			assets: [],
			highlights: []
		});
		await Promise.resolve();

		expect(mocks.createEpubSource).toHaveBeenCalledTimes(1);
		expect(mocks.updateProgress).not.toHaveBeenCalled();
	});
});

describe('BookReader chapter navigation', () => {
	it('opens an EPUB at the linked highlight chapter instead of saved progress', async () => {
		mocks.createEpubSource.mockResolvedValue(mixedDepthSource());
		const savedItem = { ...item(), chapter_locator: 'opening', chapter_offset: 4 };
		const highlights = [
			targetHighlight({ type: 'epub', chapter: 'signal', start_offset: 32, end_offset: 45 })
		];

		render(BookReader, {
			props: { item: savedItem, assets: [], highlights, targetHighlightId: 'hl_target' }
		});

		expect(await screen.findByText('Ch. 2: Signal', { selector: '.toolbar-chapter' })).toBeTruthy();
	});

	it('falls back to saved EPUB progress when the linked highlight chapter no longer exists', async () => {
		mocks.createEpubSource.mockResolvedValue(mixedDepthSource());
		const savedItem = { ...item(), chapter_locator: 'closing', chapter_offset: 9 };
		const highlights = [
			targetHighlight({ type: 'epub', chapter: 'deleted', start_offset: 32, end_offset: 45 })
		];

		render(BookReader, {
			props: { item: savedItem, assets: [], highlights, targetHighlightId: 'hl_target' }
		});

		expect(
			await screen.findByText('Ch. 3: Closing', { selector: '.toolbar-chapter' })
		).toBeTruthy();
	});

	it('opens a PDF at the linked highlight page instead of saved progress', async () => {
		const pdfSource = source();
		pdfSource.metadata = { ...pdfSource.metadata, totalChapters: 5, estimatedPages: 5 };
		mocks.createPdfSource.mockResolvedValue(pdfSource);
		const savedPdf = pdfItem({ chapter_locator: 'page:1' });
		const highlights = [
			targetHighlight({
				type: 'pdf',
				page: 3,
				x: 0,
				y: 0,
				width: 0.2,
				height: 0.1,
				text_snapshot: 'Target passage'
			})
		];

		render(BookReader, {
			props: { item: savedPdf, assets: [pdfAsset()], highlights, targetHighlightId: 'hl_target' }
		});

		expect(await screen.findByText('Page 3', { selector: '.toolbar-chapter' })).toBeTruthy();
	});

	it.each([2.5, 6])(
		'falls back to saved PDF progress when the linked highlight page %s is invalid',
		async (targetPage) => {
			const pdfSource = source();
			pdfSource.metadata = { ...pdfSource.metadata, totalChapters: 5, estimatedPages: 5 };
			mocks.createPdfSource.mockResolvedValue(pdfSource);
			const savedPdf = pdfItem({ chapter_locator: 'page:2' });
			const highlights = [
				targetHighlight({
					type: 'pdf',
					page: targetPage,
					x: 0,
					y: 0,
					width: 0.2,
					height: 0.1,
					text_snapshot: 'Target passage'
				})
			];

			render(BookReader, {
				props: { item: savedPdf, assets: [pdfAsset()], highlights, targetHighlightId: 'hl_target' }
			});

			expect(await screen.findByText('Page 2', { selector: '.toolbar-chapter' })).toBeTruthy();
		}
	);

	it('opens at a linked highlight in a chapter the contents leave out', async () => {
		mocks.createEpubSource.mockResolvedValue(unlistedChapterSource());
		const highlights = [
			targetHighlight({ type: 'epub', chapter: 'spine:1', start_offset: 3, end_offset: 9 })
		];

		render(BookReader, {
			props: { item: item(), assets: [], highlights, targetHighlightId: 'hl_target' }
		});

		expect(await screen.findByText('Chapter 2', { selector: '.toolbar-chapter' })).toBeTruthy();
		expect(screen.getByText('2 of 3 chapters')).toBeTruthy();
	});

	it('resumes a position saved in a chapter the contents leave out', async () => {
		mocks.createEpubSource.mockResolvedValue(unlistedChapterSource());
		const savedItem = { ...item(), chapter_locator: 'spine:1', chapter_offset: 4 };

		render(BookReader, { props: { item: savedItem, assets: [], highlights: [] } });

		expect(await screen.findByText('Chapter 2', { selector: '.toolbar-chapter' })).toBeTruthy();
		await fireEvent.click(screen.getByRole('button', { name: /Ch\. 3: Closing/ }));
		expect(mocks.scrollToChapter).toHaveBeenCalledWith(2, 0, undefined);
	});

	it('forwards the representative fragment when moving to the next EPUB spine', async () => {
		mocks.createEpubSource.mockResolvedValue(mixedDepthSource());

		render(BookReader, { props: { item: item(), assets: [], highlights: [] } });
		await fireEvent.click(await screen.findByRole('button', { name: /Ch\. 2: Signal/ }));

		expect(mocks.scrollToChapter).toHaveBeenCalledWith(1, 0, 'signal');
	});
});
