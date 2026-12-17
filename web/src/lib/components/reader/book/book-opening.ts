import * as apiSdk from '$lib/api';
import type {
	DocumentListEntry,
	DocumentReaderAssetResponse,
	HighlightWithNoteResponse
} from '$lib/api';
import { createEpubSource, createPdfSource, type BookSource } from './book-source';
import { findPdfSourceAsset } from './book-reader-model';
import { bookChapters, findChapter } from './book-chapters';

export interface OpenedBook {
	source: BookSource;
	index: number;
	charOffset: number;
}

type TargetLocator = HighlightWithNoteResponse['locator'];

/**
 * Loads a book and the place to open it at: the linked highlight when it can be found, else
 * the saved reading position, else the start.
 */
export async function openBook(
	item: DocumentListEntry,
	assets: DocumentReaderAssetResponse[],
	target: TargetLocator | undefined
): Promise<OpenedBook | null> {
	if (item.item_type === 'book') return openEpub(item, target);
	if (item.item_type === 'pdf') return openPdf(item, assets, target);
	return null;
}

async function openEpub(item: DocumentListEntry, target: TargetLocator | undefined) {
	const source = await createEpubSource(item.id);
	const chapters = bookChapters(source.toc, source.metadata.chapters);

	if (target?.type === 'epub') {
		const chapter = findChapter(chapters, source.toc, target.chapter);
		if (chapter) return { source, index: chapter.index, charOffset: target.start_offset ?? 0 };
	}
	const saved = findChapter(chapters, source.toc, item.chapter_locator);
	if (saved) return { source, index: saved.index, charOffset: item.chapter_offset ?? 0 };
	return { source, index: 0, charOffset: 0 };
}

async function openPdf(
	item: DocumentListEntry,
	assets: DocumentReaderAssetResponse[],
	target: TargetLocator | undefined
) {
	const pdfAsset = findPdfSourceAsset(assets);
	if (!pdfAsset) throw new Error('No PDF asset found');

	const { data } = await apiSdk.streamAsset({
		path: { document_id: item.id, asset_kind: pdfAsset.asset_kind },
		parseAs: 'blob'
	});
	if (!data) throw new Error('Failed to load PDF');
	const url = URL.createObjectURL(data);
	const source = await createPdfSource(url, { title: item.title, author: item.author });
	const targetPage = target?.type === 'pdf' ? target.page : undefined;

	if (
		typeof targetPage === 'number' &&
		Number.isInteger(targetPage) &&
		targetPage > 0 &&
		targetPage <= source.metadata.totalChapters
	) {
		return { source, index: targetPage - 1, charOffset: 0 };
	}
	if (item.chapter_locator?.startsWith('page:')) {
		const pageNum = parseInt(item.chapter_locator.slice(5), 10);
		if (!isNaN(pageNum) && pageNum > 0) {
			const maxIndex = Math.max(0, source.metadata.totalChapters - 1);
			return { source, index: Math.min(pageNum - 1, maxIndex), charOffset: 0 };
		}
	}
	return { source, index: 0, charOffset: 0 };
}
