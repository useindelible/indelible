import { get } from 'svelte/store';
import * as apiSdk from '$lib/api';
import type { HighlightWithNoteResponse } from '$lib/api';
import type { CreateHighlightBody } from '$lib/api/generated/types.gen';
import { t } from '$lib/i18n';

type Highlights = HighlightWithNoteResponse[];
type Locator = CreateHighlightBody['locator'];

interface PdfRect {
	x: number;
	y: number;
	width: number;
	height: number;
}

/** A selection the highlight toolbar asks to keep, in either book format. */
export interface HighlightSelection {
	text_content: string;
	color: string;
	start_offset?: number;
	end_offset?: number;
	chapter_id?: string;
	page?: number;
	pdf_rect?: PdfRect;
	pdf_rects?: PdfRect[];
}

/** Where the reader is: the page of a PDF, or the chapter and character offset of an EPUB. */
export interface ReadingSpot {
	isPdf: boolean;
	pageIndex: number;
	chapterId: string;
	charOffset: number;
}

export function bookmarkLocator(spot: ReadingSpot, visibleText: string): Locator {
	if (spot.isPdf) {
		return {
			type: 'pdf',
			page: spot.pageIndex + 1,
			x: 0,
			y: 0,
			width: 0.001,
			height: 0.001,
			text_snapshot: visibleText.trim() || `Page ${spot.pageIndex + 1}`
		};
	}
	return {
		type: 'epub',
		chapter: spot.chapterId,
		start_offset: spot.charOffset,
		end_offset: spot.charOffset + 1
	};
}

export function highlightLocator(selection: HighlightSelection, spot: ReadingSpot): Locator {
	if (spot.isPdf) {
		return {
			type: 'pdf',
			page: selection.page ?? spot.pageIndex + 1,
			x: selection.pdf_rect?.x ?? 0,
			y: selection.pdf_rect?.y ?? 0,
			width: selection.pdf_rect?.width ?? 0,
			height: selection.pdf_rect?.height ?? 0,
			text_snapshot: selection.text_content.slice(0, 100),
			rects: selection.pdf_rects
		};
	}
	return epubHighlightLocator(selection, spot);
}

export function epubHighlightLocator(selection: HighlightSelection, spot: ReadingSpot): Locator {
	return {
		type: 'epub',
		chapter: selection.chapter_id ?? spot.chapterId,
		start_offset: selection.start_offset ?? 0,
		end_offset: selection.end_offset ?? 0
	};
}

export function annotationErrorMessage(error: unknown): string {
	const fallback = get(t)('reader_error_save_annotation');
	if (!error || typeof error !== 'object') return fallback;
	const problem = error as {
		detail?: unknown;
		message?: unknown;
		errors?: Array<{ message?: unknown }>;
	};
	const fieldMessage = problem.errors?.find(
		(entry) => typeof entry.message === 'string' && entry.message.trim()
	)?.message;
	if (typeof fieldMessage === 'string') return fieldMessage;
	if (typeof problem.detail === 'string' && problem.detail.trim()) return problem.detail;
	if (!(error instanceof Error) && typeof problem.message === 'string' && problem.message.trim()) {
		return problem.message;
	}
	return fallback;
}

/**
 * Saves a book's highlights and bookmarks, keeping the reader's list in step with the server
 * and holding the message of the last request that failed.
 */
export class BookAnnotations {
	error = $state<string | null>(null);

	#documentId: () => string;
	#getHighlights: () => Highlights;
	#setHighlights: (next: Highlights) => void;

	constructor(
		documentId: () => string,
		getHighlights: () => Highlights,
		setHighlights: (next: Highlights) => void
	) {
		this.#documentId = documentId;
		this.#getHighlights = getHighlights;
		this.#setHighlights = setHighlights;
	}

	/** Resolves to the new highlight's id, or null when it was not saved. */
	async create(body: CreateHighlightBody): Promise<string | null> {
		try {
			const { data: created, error } = await apiSdk.createHighlight({
				path: { document_id: this.#documentId() },
				body
			});
			if (error) {
				this.#fail(error);
				return null;
			}
			if (created) {
				this.error = null;
				this.#setHighlights([...this.#getHighlights(), { ...created, note: null, tags: [] }]);
				return created.id;
			}
			this.#fail();
		} catch (error) {
			this.#fail(error);
		}
		return null;
	}

	async remove(highlightId: string) {
		try {
			const { error } = await apiSdk.deleteHighlight({ path: { highlight_id: highlightId } });
			if (error) {
				this.#fail(error);
				return;
			}
			this.error = null;
			this.#setHighlights(this.#getHighlights().filter((h) => h.id !== highlightId));
		} catch (error) {
			this.#fail(error);
		}
	}

	async recolor(highlightId: string, color: string) {
		try {
			const { data: updated, error } = await apiSdk.patchHighlight({
				path: { highlight_id: highlightId },
				body: { color }
			});
			if (error) {
				this.#fail(error);
				return;
			}
			if (updated) {
				this.error = null;
				this.#setHighlights(
					this.#getHighlights().map((h) =>
						h.id === highlightId ? { ...h, color: updated.color } : h
					)
				);
			} else {
				this.#fail();
			}
		} catch (error) {
			this.#fail(error);
		}
	}

	retag(highlightId: string, tags: string[]) {
		this.#setHighlights(
			this.#getHighlights().map((h) => (h.id === highlightId ? { ...h, tags } : h))
		);
	}

	#fail(error?: unknown) {
		this.error = annotationErrorMessage(error);
	}
}
