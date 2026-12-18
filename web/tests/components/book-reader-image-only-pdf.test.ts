import { render, screen } from '@testing-library/svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import type { DocumentReaderAssetResponse } from '$lib/api';
import { isImageOnlyPdf } from '$lib/components/reader/book/book-reader-model';
import { BookReader, item, pdfAsset, pdfItem, resetBookReaderMocks } from '../helpers/book-reader';

beforeEach(resetBookReaderMocks);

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

		expect(isImageOnlyPdf(pdfItem(), [failedExtraction])).toBe(true);
		expect(
			isImageOnlyPdf(pdfItem(), [
				{
					...failedExtraction,
					failed_reason:
						'PDF text extraction failed: failed to extract text from PDF: no extractable text'
				}
			])
		).toBe(true);
		expect(isImageOnlyPdf(item(), [failedExtraction])).toBe(false);
		expect(isImageOnlyPdf(pdfItem(), [{ ...failedExtraction, status: 'completed' }])).toBe(false);
		expect(
			isImageOnlyPdf(pdfItem(), [{ ...failedExtraction, failed_reason: 'PDF extraction failed' }])
		).toBe(false);
		expect(
			isImageOnlyPdf(pdfItem(), [
				{
					...failedExtraction,
					failed_reason:
						'PDF text extraction failed: failed to extract text from PDF: malformed content'
				}
			])
		).toBe(false);
	});

	it('explains which reading features remain available without extracted text', () => {
		const assets: DocumentReaderAssetResponse[] = [
			pdfAsset(),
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

		render(BookReader, { props: { item: pdfItem(), assets, highlights: [] } });

		expect(screen.getByText(/This PDF has no searchable text/)).toBeTruthy();
		expect(
			screen.getByText(
				/Visual reading and bookmarks still work.*Mila chat and text actions are unavailable.*OCR is not available in this release/
			)
		).toBeTruthy();
	});
});
