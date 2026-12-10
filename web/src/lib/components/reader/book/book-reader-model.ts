import type { DocumentListEntry, DocumentReaderAssetResponse } from '$lib/api';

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
