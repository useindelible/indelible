import type { DocumentListEntry, DocumentReaderAssetResponse } from '$lib/api';
import { estimatePageNumber, type TocEntry } from './book-source';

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
	/** The chapters previous and next step through, in reading order. */
	chapters: TocEntry[];
	/** The first contents entry of the chapter on screen. */
	contentsEntry?: TocEntry;
	charOffset: number;
	chapterChars: number;
	totalPages: number;
}

/** The toolbar's subtitle and page position for the place on screen. */
export function readingLabels(input: ReadingLabelsInput): { subtitle: string; progress: string } {
	const { isPdf, index, chapters, charOffset, chapterChars, totalPages } = input;
	const entry = chapters.find((e) => e.index === index) ?? input.contentsEntry;
	let subtitle = '';
	let page = 1;
	if (isPdf) {
		subtitle = `Page ${index + 1}`;
		page = index + 1;
	} else if (entry) {
		const ordinal = chapters.findIndex((e) => e.index === index);
		subtitle = `Ch. ${ordinal >= 0 ? ordinal + 1 : index + 1}: ${entry.title}`;
		page = estimatePageNumber(entry, charOffset, chapterChars);
	}
	return { subtitle, progress: totalPages > 0 ? `Page ${page} of ${totalPages}` : '' };
}
