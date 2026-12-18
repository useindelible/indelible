import { vi } from 'vitest';
import type { HighlightWithNoteResponse } from '$lib/api';
import type { BookSource } from '$lib/components/reader/book/book-source';

let intersectionCallback: IntersectionObserverCallback | undefined;

class StubIntersectionObserver implements IntersectionObserver {
	readonly root = null;
	readonly rootMargin = '';
	readonly thresholds = [];
	disconnect = vi.fn();
	observe = vi.fn();
	takeRecords = vi.fn(() => []);
	unobserve = vi.fn();

	constructor(callback: IntersectionObserverCallback) {
		intersectionCallback = callback;
	}
}

/** Stands in for the browser APIs the scroll view needs; animation frames run at once. */
export function stubScrollViewBrowser() {
	intersectionCallback = undefined;
	vi.stubGlobal('IntersectionObserver', StubIntersectionObserver);
	vi.stubGlobal('CSS', { escape: (value: string) => value });
	vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) => {
		callback(0);
		return 0;
	});
	Element.prototype.scrollIntoView = vi.fn();
}

export function isObservingChapters(): boolean {
	return intersectionCallback !== undefined;
}

/** Scrolls a chapter into view as far as the scroll view can tell, which loads it. */
export function revealChapter(chapter: HTMLElement) {
	intersectionCallback!(
		[{ isIntersecting: true, target: chapter } as unknown as IntersectionObserverEntry],
		{} as IntersectionObserver
	);
}

export function source(): BookSource {
	return {
		metadata: { title: 'Short book', totalChapters: 2 },
		toc: [
			{ id: 'chapter-0', title: 'Chapter 1', depth: 1, index: 0, chapterId: 'chapter-0' },
			{ id: 'chapter-1', title: 'Chapter 2', depth: 1, index: 1, chapterId: 'spine-1' },
			{
				id: 'chapter-1-section',
				title: 'Chapter 2 section',
				depth: 2,
				index: 1,
				chapterId: 'spine-1',
				fragment: 'section'
			}
		],
		loadPage: vi.fn(async (index) => ({
			type: 'html' as const,
			html: index === 1 ? '<h2 id="section">Section</h2>' : '<p>Opening</p>',
			title: `Chapter ${index + 1}`
		})),
		destroy: vi.fn()
	};
}

export function setScrollMetrics(element: HTMLElement, scrollHeight: number, clientHeight: number) {
	Object.defineProperties(element, {
		scrollHeight: { configurable: true, value: scrollHeight },
		clientHeight: { configurable: true, value: clientHeight }
	});
}

export function bookWithUnlistedChapter(): BookSource {
	const html: Record<number, string> = {
		0: '<p>Opening words. Read the <a href="../Text/interlude.xhtml#quiet">interlude</a>.</p>',
		1: '<p>Before the harbour.</p><p id="quiet">The quiet harbour sleeps.</p>',
		2: '<p>Closing words.</p>'
	};
	return {
		metadata: {
			title: 'Unlisted chapter',
			totalChapters: 3,
			chapters: [
				{ index: 0, href: 'opening.xhtml', title: 'Opening' },
				{ index: 1, href: 'interlude.xhtml', title: '' },
				{ index: 2, href: 'closing.xhtml', title: 'Closing' }
			]
		},
		toc: [
			{ id: 'opening', title: 'Opening', depth: 1, index: 0, spineHref: 'opening.xhtml' },
			{ id: 'closing', title: 'Closing', depth: 1, index: 2, spineHref: 'closing.xhtml' }
		],
		loadPage: vi.fn(async (index: number) => ({
			type: 'html' as const,
			html: html[index] ?? '',
			title: index === 1 ? '' : index === 0 ? 'Opening' : 'Closing'
		})),
		destroy: vi.fn()
	};
}

export function highlight(chapter: string, start: number, end: number): HighlightWithNoteResponse {
	return {
		id: 'hl_quiet',
		document_id: 'doc_1',
		color: 'green',
		text_content: 'quiet harbour',
		locator: { type: 'epub', chapter, start_offset: start, end_offset: end },
		note: null,
		tags: [],
		created_at: '2026-12-17T00:00:00Z',
		updated_at: '2026-12-17T00:00:00Z'
	};
}
