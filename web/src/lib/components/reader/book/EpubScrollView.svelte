<script lang="ts">
	import { SvelteSet, SvelteMap } from 'svelte/reactivity';
	import type { BookSource, BookPageContent } from './book-source';
	import { bookChapters, type BookChapter } from './book-chapters';
	import { t } from '$lib/i18n';
	import type { HighlightWithNoteResponse } from '$lib/api/generated/types.gen';
	import { getReaderPreferences } from '$lib/stores/reader-preferences.svelte';
	import { sanitizeChapterHtml } from '$lib/utils/sanitize-html';
	import { applyHighlights, resolveHighlightRanges } from '../highlight-utils';
	import { getVisibleHighlightAnchors } from '../highlight-toolbar-model';
	import { hasScrollableOverflow, scrollProgressPercent } from '../progress-geometry';
	import { textPositionAt } from './restore-position';
	import EpubChapterSection from './EpubChapterSection.svelte';

	interface Props {
		source: BookSource;
		highlights: HighlightWithNoteResponse[];
		initialChapterIndex?: number;
		initialCharOffset?: number;
		onChapterChange?: (index: number, chapterId: string) => void;
		onActiveEntryChange?: (entryId: string) => void;
		onProgress?: (progress: number, chapterIndex: number, charOffset: number) => void;
		scrollContainerEl?: HTMLDivElement;
	}

	let {
		source,
		highlights,
		initialChapterIndex = 0,
		initialCharOffset = 0,
		onChapterChange,
		onActiveEntryChange,
		onProgress,
		scrollContainerEl = $bindable()
	}: Props = $props();

	const prefs = getReaderPreferences();
	const sepiaTheme = $derived(prefs.theme === 'sepia' ? 'sepia' : undefined);

	const chapterEntries = $derived(bookChapters(source.toc, source.metadata.chapters));

	let containerEl = $state<HTMLDivElement | undefined>(undefined);
	let currentChapterIndex = $state(initialChapterIndex);
	let hasScrolledToInitial = $state(initialChapterIndex <= 0 && initialCharOffset <= 0);
	let loadedChapterVersion = $state(0);
	// Where the last scrollToChapter call was headed when its chapter had not loaded yet.
	let pendingTarget: { index: number; charOffset: number; fragment?: string } | undefined;
	let currentActiveEntryId = $state<string>('');

	$effect(() => {
		scrollContainerEl = containerEl;
	});

	const loadedChapters = new SvelteMap<number, BookPageContent>();
	const chapterBodyEls = new SvelteMap<number, HTMLDivElement>();
	const loadingChapters = new SvelteSet<number>();
	let observer: IntersectionObserver | null = null;

	$effect(() => {
		if (!containerEl || !hasScrolledToInitial) return;

		observer = new IntersectionObserver(handleIntersection, {
			root: containerEl,
			rootMargin: '400px 0px'
		});

		const wrappers = containerEl.querySelectorAll<HTMLElement>('[data-chapter-index]');
		wrappers.forEach((el) => observer!.observe(el));

		return () => {
			observer?.disconnect();
			observer = null;
			loadedChapters.clear();
			chapterBodyEls.clear();
		};
	});

	// Scroll to initial chapter after mount
	$effect(() => {
		if (!containerEl || hasScrolledToInitial) return;
		if (initialChapterIndex <= 0 && initialCharOffset <= 0) {
			hasScrolledToInitial = true;
			return;
		}
		void loadedChapterVersion;

		const target = containerEl.querySelector<HTMLElement>(
			`[data-chapter-index="${initialChapterIndex}"]`
		);
		if (!target) return;

		if (!loadedChapters.has(initialChapterIndex)) {
			void loadChapter(initialChapterIndex, target);
			return;
		}

		requestAnimationFrame(() => {
			if (!containerEl) return;

			if (initialCharOffset > 0) {
				const bodyEl = chapterBodyEls.get(initialChapterIndex);
				const position = bodyEl ? textPositionAt(bodyEl, initialCharOffset) : null;
				if (position) {
					const range = document.createRange();
					range.setStart(position.node, position.offset);
					range.collapse(true);
					const rect = range.getBoundingClientRect();
					const scrollRect = containerEl.getBoundingClientRect();
					containerEl.scrollTop += rect.top - scrollRect.top - 100;
					hasScrolledToInitial = true;
					return;
				}
			}

			containerEl.scrollTop = Math.max(0, target.offsetTop - 8);
			hasScrolledToInitial = true;
		});
	});

	// Scroll events also come from our own smooth scrolling, so only input the reader gives
	// marks a scroll by hand; a pointer press on the container itself is its scrollbar.
	$effect(() => {
		const el = containerEl;
		if (!el) return;
		const drop = () => {
			pendingTarget = undefined;
		};
		const dropOnScrollbar = (event: PointerEvent) => {
			if (event.target === el) drop();
		};
		el.addEventListener('wheel', drop, { passive: true });
		el.addEventListener('touchmove', drop, { passive: true });
		el.addEventListener('keydown', drop);
		el.addEventListener('pointerdown', dropOnScrollbar);
		return () => {
			el.removeEventListener('wheel', drop);
			el.removeEventListener('touchmove', drop);
			el.removeEventListener('keydown', drop);
			el.removeEventListener('pointerdown', dropOnScrollbar);
		};
	});

	// Re-apply highlights when highlights array changes
	$effect(() => {
		void highlights;
		applyAllHighlights();
	});

	function handleIntersection(entries: IntersectionObserverEntry[]) {
		for (const entry of entries) {
			const el = entry.target as HTMLElement;
			const index = parseInt(el.dataset.chapterIndex ?? '-1', 10);
			if (index < 0) continue;

			if (entry.isIntersecting && !loadedChapters.has(index)) {
				loadChapter(index, el);
			}
		}
		if (hasScrolledToInitial) updateCurrentChapter();
	}

	function updateCurrentChapter() {
		if (!containerEl) return;
		const containerRect = containerEl.getBoundingClientRect();
		const topEdge = containerRect.top + 100;

		const wrappers = containerEl.querySelectorAll<HTMLElement>('[data-chapter-index]');
		let active = chapterEntries[0]?.index ?? 0;

		for (const wrapper of wrappers) {
			const rect = wrapper.getBoundingClientRect();
			if (rect.top <= topEdge) {
				active = parseInt(wrapper.dataset.chapterIndex ?? '0', 10);
			} else {
				break;
			}
		}

		if (active !== currentChapterIndex) {
			currentChapterIndex = active;
			const chapter = chapterEntries.find((e) => e.index === active);
			onChapterChange?.(active, chapter?.key ?? '');
		}

		// Determine which specific TOC entry is active by checking fragment anchors
		const bodyEl = chapterBodyEls.get(active);
		if (bodyEl) {
			const entriesForChapter = source.toc.filter((e) => e.index === active);
			let bestId = entriesForChapter[0]?.id ?? '';

			for (const tocEntry of entriesForChapter) {
				if (!tocEntry.fragment) continue;
				const anchor =
					bodyEl.querySelector<HTMLElement>(`#${CSS.escape(tocEntry.fragment)}`) ??
					bodyEl.querySelector<HTMLElement>(`[name="${CSS.escape(tocEntry.fragment)}"]`);
				if (anchor) {
					const anchorRect = anchor.getBoundingClientRect();
					if (anchorRect.top <= topEdge) {
						bestId = tocEntry.id;
					}
				}
			}

			if (bestId !== currentActiveEntryId) {
				currentActiveEntryId = bestId;
				onActiveEntryChange?.(bestId);
			}
		}

		onProgress?.(
			scrollProgressPercent(containerEl),
			active,
			estimateFirstVisibleCharOffset(active, topEdge)
		);
	}

	function estimateFirstVisibleCharOffset(chapterIndex: number, topEdge: number): number {
		const bodyEl = chapterBodyEls.get(chapterIndex);
		if (!bodyEl) return 0;

		const walker = document.createTreeWalker(bodyEl, NodeFilter.SHOW_TEXT);
		let charCount = 0;
		let node = walker.nextNode();

		while (node) {
			const textLength = node.textContent?.length ?? 0;
			if (textLength === 0) {
				node = walker.nextNode();
				continue;
			}

			const range = document.createRange();
			range.selectNodeContents(node);
			const rects = Array.from(range.getClientRects());
			range.detach();

			const visibleRect = rects.find((rect) => rect.bottom >= topEdge);
			if (visibleRect) {
				if (visibleRect.top >= topEdge || visibleRect.height <= 0) return charCount;
				const visibleFraction = Math.min(
					1,
					Math.max(0, (topEdge - visibleRect.top) / visibleRect.height)
				);
				return charCount + Math.floor(textLength * visibleFraction);
			}

			charCount += textLength;
			node = walker.nextNode();
		}

		return bodyEl.textContent?.length ?? 0;
	}

	async function loadChapter(index: number, wrapperEl: HTMLElement) {
		if (loadedChapters.has(index) || loadingChapters.has(index)) return;
		loadingChapters.add(index);

		try {
			const content = await source.loadPage(index);
			if (content.type !== 'html') return;
			loadedChapters.set(index, content);
			loadedChapterVersion += 1;

			const sanitized = sanitizeChapterHtml(content.html);

			const titleEl = wrapperEl.querySelector('.chapter-title') as HTMLElement;
			const labelEl = wrapperEl.querySelector('.chapter-label') as HTMLElement;
			const bodyEl = wrapperEl.querySelector('.book-body') as HTMLDivElement;
			const placeholder = wrapperEl.querySelector('.chapter-placeholder') as HTMLElement;

			const position = chapterEntries.findIndex((chapter) => chapter.index === index);
			if (titleEl) {
				titleEl.textContent =
					content.title || $t('reader_chapter_fallback', { values: { number: position + 1 } });
			}
			if (labelEl) {
				labelEl.textContent = content.title.match(/^\d/)
					? $t('reader_chapter_fallback', { values: { number: content.title.split(/\s/)[0] } })
					: '';
			}
			if (bodyEl) {
				bodyEl.innerHTML = sanitized;
				chapterBodyEls.set(index, bodyEl);
				applyHighlightsForChapter(index, bodyEl);

				if (pendingTarget?.index === index) {
					const { charOffset, fragment } = pendingTarget;
					requestAnimationFrame(() => {
						if (pendingTarget?.index === index) scrollToChapter(index, charOffset, fragment);
					});
				}
			}
			if (placeholder) placeholder.remove();
		} catch {
			// Chapter load failed
		} finally {
			loadingChapters.delete(index);
		}
	}

	function applyAllHighlights() {
		for (const [index, bodyEl] of chapterBodyEls) {
			applyHighlightsForChapter(index, bodyEl);
		}
	}

	function applyHighlightsForChapter(index: number, bodyEl: HTMLDivElement) {
		const chapter = chapterEntries.find((e) => e.index === index);
		if (!chapter) return;
		const anchors = getVisibleHighlightAnchors(highlights, 'epub', chapter.key);
		applyHighlights(bodyEl, resolveHighlightRanges(bodyEl, anchors).ranges);
	}

	function handleScroll() {
		if (!hasScrolledToInitial) return;
		updateCurrentChapter();
	}

	function estimateChapterHeight(entry: BookChapter): number {
		const words = entry.wordCount ?? 200;
		const linesPerWord = 1 / 8;
		const lineHeight = (prefs.fontSize ?? 18) * (prefs.lineHeight ?? 1.75);
		return Math.max(200, words * linesPerWord * lineHeight + 120);
	}

	function handleContentClick(e: MouseEvent) {
		const anchor = (e.target as HTMLElement).closest('a');
		if (!anchor) return;

		const rawHref = anchor.getAttribute('href');
		if (!rawHref) return;

		// External links: open in new tab, don't hijack
		if (/^https?:\/\/|^mailto:/i.test(rawHref)) {
			e.preventDefault();
			window.open(rawHref, '_blank', 'noopener,noreferrer');
			return;
		}

		// All intra-EPUB links: prevent browser navigation
		e.preventDefault();

		if (rawHref.startsWith('#')) {
			scrollToEpubFragment(rawHref.slice(1));
			return;
		}

		// Cross-chapter link: e.g. "notes.xhtml#fn4-ch8" or "../Text/notes.xhtml"
		const hashIdx = rawHref.indexOf('#');
		const pathPart = hashIdx >= 0 ? rawHref.slice(0, hashIdx) : rawHref;
		const fragment = hashIdx >= 0 ? rawHref.slice(hashIdx + 1) : undefined;
		const basename = pathPart.split('/').pop() ?? pathPart;

		// Find the spine entry whose spineHref basename matches the link filename
		const targetEntry = chapterEntries.find((entry) => {
			if (!entry.spineHref) return false;
			const entryBasename = entry.spineHref.split('/').pop() ?? entry.spineHref;
			return entryBasename === basename;
		});

		if (targetEntry) {
			scrollToChapter(targetEntry.index, 0, fragment);
			return;
		}

		// Fallback: if we have a fragment, scan all loaded chapter bodies for the anchor
		if (fragment) {
			scrollToEpubFragment(fragment);
		}
	}

	function scrollToEpubFragment(fragment: string) {
		for (const [, bodyEl] of chapterBodyEls) {
			const anchor =
				bodyEl.querySelector<HTMLElement>(`#${CSS.escape(fragment)}`) ??
				bodyEl.querySelector<HTMLElement>(`[name="${CSS.escape(fragment)}"]`);
			if (anchor) {
				anchor.scrollIntoView({ behavior: 'smooth', block: 'start' });
				return;
			}
		}
	}

	/** The text of a loaded chapter, which reading offsets count through; empty until it loads. */
	export function chapterText(index: number): string {
		return chapterBodyEls.get(index)?.textContent ?? '';
	}

	export function scrollToChapter(index: number, charOffset = 0, fragment?: string) {
		pendingTarget = undefined;
		if (!containerEl) return;
		const target = containerEl.querySelector<HTMLElement>(`[data-chapter-index="${index}"]`);
		if (!target) return;

		if (!hasScrollableOverflow(containerEl)) {
			const firstEntry = source.toc.find((entry) => entry.index === index);
			const targetEntry = fragment
				? source.toc.find((entry) => entry.index === index && entry.fragment === fragment)
				: firstEntry;

			currentChapterIndex = index;
			currentActiveEntryId = targetEntry?.id ?? firstEntry?.id ?? '';
			onChapterChange?.(index, chapterEntries.find((c) => c.index === index)?.key ?? '');
			onActiveEntryChange?.(currentActiveEntryId);
			onProgress?.(scrollProgressPercent(containerEl), index, charOffset);
			return;
		}

		const bodyEl = chapterBodyEls.get(index);
		if (!bodyEl && (fragment || charOffset > 0)) {
			pendingTarget = { index, charOffset, fragment };
		}

		if (fragment && bodyEl) {
			const anchor =
				bodyEl.querySelector<HTMLElement>(`#${CSS.escape(fragment)}`) ??
				bodyEl.querySelector<HTMLElement>(`[name="${CSS.escape(fragment)}"]`);
			if (anchor) {
				anchor.scrollIntoView({ behavior: 'smooth', block: 'start' });
				return;
			}
		}

		if (charOffset > 0 && bodyEl) {
			const walker = document.createTreeWalker(bodyEl, NodeFilter.SHOW_TEXT);
			let charCount = 0;
			let node = walker.nextNode();
			while (node) {
				const len = node.textContent?.length ?? 0;
				if (charCount + len >= charOffset) {
					const range = document.createRange();
					range.setStart(node, Math.min(charOffset - charCount, len));
					range.collapse(true);
					const rect = range.getBoundingClientRect();
					const scrollRect = containerEl!.getBoundingClientRect();
					containerEl!.scrollTo({
						top: containerEl!.scrollTop + rect.top - scrollRect.top - 100,
						behavior: 'smooth'
					});
					return;
				}
				charCount += len;
				node = walker.nextNode();
			}
		}

		target.scrollIntoView({ behavior: 'smooth', block: 'start' });
	}
</script>

<div class="epub-scroll-container" bind:this={containerEl} onscroll={handleScroll}>
	<div
		class="epub-scroll-content"
		data-reader-theme={sepiaTheme}
		style:--reader-font-family={prefs.fontFamily}
		style:--reader-font-size="{prefs.fontSize}px"
		style:--reader-line-height={prefs.lineHeight}
		style:--reader-content-width="{prefs.contentWidth}px"
		style:--reader-paragraph-spacing="{prefs.paragraphSpacing}em"
		style:--reader-text-align={prefs.textAlign}
		onclick={handleContentClick}
	>
		{#each chapterEntries as entry (entry.index)}
			<EpubChapterSection
				index={entry.index}
				chapterId={entry.key}
				placeholderHeight={estimateChapterHeight(entry)}
			/>
		{/each}
	</div>
</div>

<style>
	.epub-scroll-container {
		flex: 1;
		overflow-y: auto;
		overflow-x: hidden;
		padding: 40px 0 80px;
	}

	.epub-scroll-container::-webkit-scrollbar {
		width: 6px;
	}

	.epub-scroll-container::-webkit-scrollbar-track {
		background: transparent;
	}

	.epub-scroll-container::-webkit-scrollbar-thumb {
		background: var(--text-quaternary);
		border-radius: 3px;
	}

	.epub-scroll-content {
		max-width: var(--reader-content-width, 680px);
		margin: 0 auto;
		padding: 0 40px;
		width: 100%;
	}

	/* Sepia theme overrides */
	.epub-scroll-content[data-reader-theme='sepia'] {
		--reader-bg: #f5edda;
		--reader-text: #5b4636;
		--reader-text-secondary: #8b7355;
	}

	.epub-scroll-content[data-reader-theme='sepia'] :global(*) {
		color: var(--reader-text);
	}

	@media (max-width: 599px) {
		.epub-scroll-content {
			padding: 0 20px;
		}
	}
</style>
