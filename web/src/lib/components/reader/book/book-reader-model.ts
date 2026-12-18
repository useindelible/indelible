import type { DocumentListEntry, DocumentReaderAssetResponse } from '$lib/api';
import type { Translate } from '$lib/i18n';
import { chapterLabel, type BookChapter } from './book-chapters';
import { estimatePageNumber } from './book-source';

const IMAGE_ONLY_PDF_REASONS = [
	'PDF text extraction produced no text',
	'PDF text extraction failed: failed to extract text from PDF: no extractable text'
];

export function isImageOnlyPdf(
	item: DocumentListEntry,
	assets: DocumentReaderAssetResponse[]
): boolean {
	return (
		item.item_type === 'pdf' &&
		assets.some(
			(asset) =>
				asset.asset_kind === 'extracted_text' &&
				asset.status === 'failed' &&
				IMAGE_ONLY_PDF_REASONS.includes(asset.failed_reason ?? '')
		)
	);
}

const PDF_SOURCE_ASSET_KINDS = new Set(['pdf', 'original', 'original_upload']);

export function findPdfSourceAsset(
	assets: DocumentReaderAssetResponse[]
): DocumentReaderAssetResponse | undefined {
	return assets.find((asset) => PDF_SOURCE_ASSET_KINDS.has(asset.asset_kind));
}

export function isBookSourceReady(
	item: DocumentListEntry,
	assets: DocumentReaderAssetResponse[]
): boolean {
	const sourceAsset =
		item.item_type === 'book'
			? assets.find((asset) => asset.asset_kind === 'epub')
			: findPdfSourceAsset(assets);
	return sourceAsset?.status.toLowerCase() === 'completed';
}

export interface ReadingLabelsInput {
	isPdf: boolean;
	index: number;
	/** The book's chapters in reading order; unused for a PDF. */
	chapters: BookChapter[];
	charOffset: number;
	chapterChars: number;
	totalPages: number;
}

/** The toolbar's subtitle and page position for the place on screen. */
export function readingLabels(
	input: ReadingLabelsInput,
	translate: Translate
): { subtitle: string; progress: string } {
	const { isPdf, index, chapters, charOffset, chapterChars, totalPages } = input;
	const position = chapters.findIndex((chapter) => chapter.index === index);
	const chapter = chapters[position];
	let subtitle = '';
	let page = 1;
	if (isPdf) {
		subtitle = translate('reader_page_label', { values: { number: index + 1 } });
		page = index + 1;
	} else if (chapter) {
		subtitle = chapterLabel(chapter, position + 1, translate);
		page = estimatePageNumber(chapter, charOffset, chapterChars);
	}
	const progress =
		totalPages > 0
			? translate('reader_page_position', { values: { current: page, total: totalPages } })
			: '';
	return { subtitle, progress };
}
