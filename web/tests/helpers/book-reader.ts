import { vi } from 'vitest';
import type {
	DocumentListEntry,
	DocumentReaderAssetResponse,
	HighlightResponse,
	HighlightWithNoteResponse
} from '$lib/api';
import type { BookSource } from '$lib/components/reader/book/book-source';

const hoistedMocks = vi.hoisted(() => ({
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
		createHighlight: (...args: unknown[]) => hoistedMocks.createHighlight(...args),
		streamAsset: (...args: unknown[]) => hoistedMocks.streamAsset(...args),
		updateProgress: (...args: unknown[]) => hoistedMocks.updateProgress(...args)
	};
});
vi.mock('$lib/components/reader/book/book-source', async (importOriginal) => {
	const original = await importOriginal<typeof import('$lib/components/reader/book/book-source')>();
	return {
		...original,
		createEpubSource: (...args: unknown[]) => hoistedMocks.createEpubSource(...args),
		createPdfSource: (...args: unknown[]) => hoistedMocks.createPdfSource(...args)
	};
});
vi.mock('$lib/components/reader/book/PdfScrollView.svelte', () => ({
	default: vi.fn(() => ({ c: vi.fn(), m: vi.fn(), p: vi.fn(), d: vi.fn() }))
}));
vi.mock('$lib/components/reader/book/EpubScrollView.svelte', () => ({
	default: vi.fn(() => ({
		scrollToChapter: hoistedMocks.scrollToChapter,
		chapterText: hoistedMocks.chapterText
	}))
}));

// vi.hoisted values cannot be exported directly.
export const mocks = hoistedMocks;

// Re-exported so test files only reach the reader through this module, after its mocks are set.
import BookReaderView from '$lib/components/reader/book/BookReader.svelte';
export const BookReader = BookReaderView;

export function resetBookReaderMocks() {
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
}

export function source(): BookSource {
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

export function mixedDepthSource(): BookSource {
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

export function unlistedChapterSource(): BookSource {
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

export function targetHighlight(
	locator: HighlightWithNoteResponse['locator']
): HighlightWithNoteResponse {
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

export function item(): DocumentListEntry {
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

export function pdfItem(overrides: Partial<DocumentListEntry> = {}): DocumentListEntry {
	return { ...item(), item_type: 'pdf', document_type: 'pdf', ...overrides } as DocumentListEntry;
}

export function pdfAsset(): DocumentReaderAssetResponse {
	return {
		id: 'asset_pdf',
		asset_kind: 'pdf',
		content_type: 'application/pdf',
		created_at: '2026-08-12T00:00:00Z',
		size_bytes: 100,
		status: 'completed'
	};
}

export function createdBookmark(): HighlightResponse {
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
