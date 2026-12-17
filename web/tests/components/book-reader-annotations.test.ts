import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type {
	DocumentListEntry,
	DocumentReaderAssetResponse,
	HighlightResponse,
	HighlightWithNoteResponse
} from '$lib/api';
import type { BookSource } from '$lib/components/reader/book/book-source';
import { isImageOnlyPdf } from '$lib/components/reader/book/book-reader-model';

const mocks = vi.hoisted(() => ({
	createHighlight: vi.fn(),
	createEpubSource: vi.fn(),
	createPdfSource: vi.fn(),
	scrollToChapter: vi.fn(),
	chapterText: vi.fn((): string => ''),
	streamAsset: vi.fn(),
	updateProgress: vi.fn(async () => ({ data: {} }))
}));

vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn() }));
vi.mock('$app/paths', () => ({ resolve: (path: string) => path }));
vi.mock('$app/environment', () => ({ browser: true }));
vi.mock('$lib/styles/theme', () => ({ applyTheme: vi.fn(), getSavedTheme: vi.fn(() => 'system') }));
vi.mock('$lib/api', async (importOriginal) => {
	const original = await importOriginal<typeof import('$lib/api')>();
	return {
		...original,
		createHighlight: (...args: unknown[]) => mocks.createHighlight(...args),
		streamAsset: (...args: unknown[]) => mocks.streamAsset(...args),
		updateProgress: (...args: unknown[]) => mocks.updateProgress(...args)
	};
});
vi.mock('$lib/components/reader/book/book-source', async (importOriginal) => {
	const original = await importOriginal<typeof import('$lib/components/reader/book/book-source')>();
	return {
		...original,
		createEpubSource: (...args: unknown[]) => mocks.createEpubSource(...args),
		createPdfSource: (...args: unknown[]) => mocks.createPdfSource(...args)
	};
});
vi.mock('$lib/components/reader/book/PdfScrollView.svelte', () => ({
	default: vi.fn(() => ({ c: vi.fn(), m: vi.fn(), p: vi.fn(), d: vi.fn() }))
}));
vi.mock('$lib/components/reader/book/EpubScrollView.svelte', () => ({
	default: vi.fn(() => ({
		scrollToChapter: mocks.scrollToChapter,
		chapterText: mocks.chapterText
	}))
}));

import BookReader from '$lib/components/reader/book/BookReader.svelte';

function source(): BookSource {
	return {
		metadata: {
			title: 'Annotation Boundaries',
			author: 'Indelible',
			totalChapters: 1
		},
		toc: [
			{
				id: 'chapter-1',
				title: 'Chapter 1',
				depth: 1,
				index: 0,
				wordCount: 100,
				startPage: 1
			}
		],
		async loadPage() {
			return {
				type: 'html',
				html: '<p>Chapter body</p>',
				title: 'Chapter 1'
			};
		},
		destroy() {}
	};
}

function mixedDepthSource(): BookSource {
	return {
		...source(),
		metadata: { title: 'Mixed Depth', author: 'Indelible', totalChapters: 3 },
		toc: [
			{ id: 'opening', title: 'Opening', depth: 1, index: 0 },
			{ id: 'signal', title: 'Signal', depth: 2, index: 1, fragment: 'signal' },
			{ id: 'closing', title: 'Closing', depth: 1, index: 2 }
		]
	};
}

function unlistedChapterSource(): BookSource {
	return {
		...source(),
		metadata: {
			title: 'Unlisted',
			totalChapters: 3,
			chapters: [
				{ index: 0, href: 'opening.xhtml', title: 'Opening' },
				{ index: 1, href: 'interlude.xhtml', title: '' },
				{ index: 2, href: 'closing.xhtml', title: 'Closing' }
			]
		},
		toc: [
			{ id: 'opening', title: 'Opening', depth: 1, index: 0 },
			{ id: 'closing', title: 'Closing', depth: 1, index: 2 }
		]
	};
}

function targetHighlight(locator: HighlightWithNoteResponse['locator']): HighlightWithNoteResponse {
	return {
		id: 'hl_target',
		document_id: 'doc_1',
		color: 'yellow',
		text_content: 'Target passage',
		locator,
		note: null,
		tags: [],
		created_at: '2026-08-11T00:00:00Z',
		updated_at: '2026-08-11T00:00:00Z'
	};
}

function item(): DocumentListEntry {
	return {
		id: 'doc_1',
		document_id: 'doc_1',
		title: 'Annotation Boundaries',
		document_type: 'book',
		item_type: 'book',
		object: 'library_entry',
		source: 'manual',
		created_at: '2026-08-11T00:00:00Z',
		updated_at: '2026-08-11T00:00:00Z',
		saved_at: '2026-08-11T00:00:00Z',
		triage_state: 'inbox',
		is_favorite: false,
		is_shortlisted: false,
		progress_percent: 0
	} as DocumentListEntry;
}

function createdBookmark(): HighlightResponse {
	return {
		id: 'hl_1',
		color: 'bookmark',
		text_content: 'Bookmark',
		locator: {
			type: 'epub',
			chapter: 'chapter-1',
			start_offset: 0,
			end_offset: 0
		},
		created_at: '2026-08-11T00:00:00Z',
		updated_at: '2026-08-11T00:00:00Z'
	};
}

beforeEach(() => {
	Object.defineProperty(URL, 'createObjectURL', {
		configurable: true,
		value: vi.fn(() => 'blob:indelible-test')
	});
	mocks.createHighlight.mockReset();
	mocks.createEpubSource.mockReset().mockResolvedValue(source());
	mocks.createPdfSource.mockReset().mockResolvedValue(source());
	mocks.scrollToChapter.mockReset();
	mocks.chapterText.mockReset().mockReturnValue('');
	mocks.streamAsset.mockReset().mockResolvedValue({ data: new Blob(['pdf']) });
	mocks.updateProgress.mockClear();
});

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
		const pdfItem = {
			...item(),
			item_type: 'pdf',
			document_type: 'pdf',
			chapter_locator: 'page:1'
		} as DocumentListEntry;
		const assets: DocumentReaderAssetResponse[] = [
			{
				id: 'asset_pdf',
				asset_kind: 'pdf',
				content_type: 'application/pdf',
				created_at: '2026-08-12T00:00:00Z',
				size_bytes: 100,
				status: 'completed'
			}
		];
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
			props: { item: pdfItem, assets, highlights, targetHighlightId: 'hl_target' }
		});

		expect(await screen.findByText('Page 3', { selector: '.toolbar-chapter' })).toBeTruthy();
	});

	it.each([2.5, 6])(
		'falls back to saved PDF progress when the linked highlight page %s is invalid',
		async (targetPage) => {
			const pdfSource = source();
			pdfSource.metadata = { ...pdfSource.metadata, totalChapters: 5, estimatedPages: 5 };
			mocks.createPdfSource.mockResolvedValue(pdfSource);
			const pdfItem = {
				...item(),
				item_type: 'pdf',
				document_type: 'pdf',
				chapter_locator: 'page:2'
			} as DocumentListEntry;
			const assets: DocumentReaderAssetResponse[] = [
				{
					id: 'asset_pdf',
					asset_kind: 'pdf',
					content_type: 'application/pdf',
					created_at: '2026-08-12T00:00:00Z',
					size_bytes: 100,
					status: 'completed'
				}
			];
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
				props: { item: pdfItem, assets, highlights, targetHighlightId: 'hl_target' }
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

describe('BookReader image-only PDFs', () => {
	it('recognizes only the controlled image-only PDF extraction failures', () => {
		const failedExtraction: DocumentReaderAssetResponse = {
			id: 'asset_text',
			asset_kind: 'extracted_text',
			content_type: 'text/plain',
			created_at: '2026-08-12T00:00:00Z',
			size_bytes: 0,
			status: 'failed',
			failed_reason: 'PDF text extraction produced no text'
		};

		expect(isImageOnlyPdf({ ...item(), item_type: 'pdf' }, [failedExtraction])).toBe(true);
		expect(
			isImageOnlyPdf({ ...item(), item_type: 'pdf' }, [
				{
					...failedExtraction,
					failed_reason:
						'PDF text extraction failed: failed to extract text from PDF: no extractable text'
				}
			])
		).toBe(true);
		expect(isImageOnlyPdf(item(), [failedExtraction])).toBe(false);
		expect(
			isImageOnlyPdf({ ...item(), item_type: 'pdf' }, [
				{ ...failedExtraction, status: 'completed' }
			])
		).toBe(false);
		expect(
			isImageOnlyPdf({ ...item(), item_type: 'pdf' }, [
				{ ...failedExtraction, failed_reason: 'PDF extraction failed' }
			])
		).toBe(false);
		expect(
			isImageOnlyPdf({ ...item(), item_type: 'pdf' }, [
				{
					...failedExtraction,
					failed_reason:
						'PDF text extraction failed: failed to extract text from PDF: malformed content'
				}
			])
		).toBe(false);
	});

	it('explains which reading features remain available without extracted text', () => {
		const pdfItem = { ...item(), item_type: 'pdf', document_type: 'pdf' } as DocumentListEntry;
		const assets: DocumentReaderAssetResponse[] = [
			{
				id: 'asset_pdf',
				asset_kind: 'pdf',
				content_type: 'application/pdf',
				created_at: '2026-08-12T00:00:00Z',
				size_bytes: 100,
				status: 'completed'
			},
			{
				id: 'asset_text',
				asset_kind: 'extracted_text',
				content_type: 'text/plain',
				created_at: '2026-08-12T00:00:00Z',
				size_bytes: 0,
				status: 'failed',
				failed_reason: 'PDF text extraction produced no text'
			}
		];

		render(BookReader, { props: { item: pdfItem, assets, highlights: [] } });

		expect(screen.getByText(/This PDF has no searchable text/)).toBeTruthy();
		expect(
			screen.getByText(
				/Visual reading and bookmarks still work.*Mila chat and text actions are unavailable.*OCR is not available in this release/
			)
		).toBeTruthy();
	});
});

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
