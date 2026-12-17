<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import { goto, afterNavigate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { browser } from '$app/environment';
	import * as apiSdk from '$lib/api';
	import type {
		DocumentListEntry,
		DocumentReaderAssetResponse,
		HighlightWithNoteResponse
	} from '$lib/api';
	import type { BookSource } from './book-source';
	import { epubChapterSequence } from './book-source';
	import ReaderToolbar from '$lib/components/reader/ReaderToolbar.svelte';
	import TypographyPopover from '$lib/components/reader/TypographyPopover.svelte';
	import HighlightToolbar from '$lib/components/reader/HighlightToolbar.svelte';
	import type { SidebarTab } from './BookSidebar.svelte';
	import BookSidebarDock from './BookSidebarDock.svelte';
	import BookDetailDock from './BookDetailDock.svelte';
	import BookReaderNotices from './BookReaderNotices.svelte';
	import PdfScrollView from './PdfScrollView.svelte';
	import EpubScrollView from './EpubScrollView.svelte';
	import BookNavBar from './BookNavBar.svelte';
	import { isImageOnlyPdf, readingLabels } from './book-reader-model';
	import {
		BookAnnotations,
		bookmarkLocator,
		epubHighlightLocator,
		highlightLocator,
		type HighlightSelection,
		type ReadingSpot
	} from './book-annotations.svelte';
	import { openBook } from './book-opening';
	import { createProgressSaver } from '$lib/components/reader/progress-saver';
	import { getReaderPreferences } from '$lib/stores/reader-preferences.svelte';
	import { getViewport } from '$lib/stores/viewport.svelte';
	import { registerShortcuts } from '$lib/shortcuts/registry.svelte';
	import { applyTheme, getSavedTheme } from '$lib/styles/theme';
	import { t } from '$lib/i18n';

	interface Props {
		item: DocumentListEntry;
		assets: DocumentReaderAssetResponse[];
		highlights: HighlightWithNoteResponse[];
		targetHighlightId?: string | null;
	}

	let { item, assets, highlights: initialHighlights, targetHighlightId = null }: Props = $props();

	const prefs = getReaderPreferences();
	const vp = getViewport();

	let source = $state<BookSource | null>(null);
	let currentIndex = $state(0);
	let pageLoading = $state(true);
	let initError = $state<string | null>(null);
	let sidebarTab = $state<SidebarTab>('contents');
	let sidebarOpen = $state(true);
	let detailPanelOpen = $state(true);

	// Both compact-width panels are session-only state.
	let compactDetailOpen = $state(false);
	let mobileTocOpen = $state(false);

	const detailOpen = $derived(vp.isCompact ? compactDetailOpen : detailPanelOpen);

	function toggleDetailPanel() {
		if (vp.isCompact) {
			compactDetailOpen = !compactDetailOpen;
		} else {
			detailPanelOpen = !detailPanelOpen;
		}
	}
	let activeEntryId = $state<string | null>(null);
	let highlights = $derived(initialHighlights);
	const annotations = new BookAnnotations(
		() => item.id,
		() => highlights,
		(next) => (highlights = next)
	);

	let aaButtonEl = $state<HTMLButtonElement | undefined>(undefined);
	let showTypography = $state(false);
	let chapterBodyEl = $state<HTMLDivElement | undefined>(undefined);
	let pdfScrollContainerEl = $state<HTMLDivElement | undefined>(undefined);
	let pdfScrollViewRef = $state<PdfScrollView | undefined>(undefined);
	let epubScrollContainerEl = $state<HTMLDivElement | undefined>(undefined);
	let epubScrollViewRef = $state<EpubScrollView | undefined>(undefined);

	let progressSaver = $state<ReturnType<typeof createProgressSaver> | null>(null);
	let currentCharOffset = $state(0);
	let progress = $state(item.progress_percent ?? 0);
	let backHref = $state<string | null>(null);

	afterNavigate((nav) => {
		if (nav.from?.url) {
			backHref = nav.from.url.pathname + nav.from.url.search;
		}
	});

	const isPdf = $derived(item.item_type === 'pdf');
	const textAvailable = $derived(!isImageOnlyPdf(item, assets));

	const toc = $derived(source?.toc ?? []);
	const metadata = $derived(source?.metadata ?? { totalChapters: 0 });
	const totalPages = $derived(metadata.estimatedPages ?? metadata.totalChapters);

	const currentTocEntry = $derived(toc.find((e) => e.index === currentIndex));
	const navigableEntries = $derived(epubChapterSequence(toc));
	const labels = $derived(
		readingLabels({
			isPdf,
			index: currentIndex,
			chapters: navigableEntries,
			contentsEntry: currentTocEntry,
			charOffset: currentCharOffset,
			chapterChars: chapterBodyEl?.textContent?.length ?? 1,
			totalPages
		})
	);

	const hideDetailPanel = $derived(sidebarTab === 'search' && sidebarOpen);

	const sepiaActive = $derived(prefs.theme === 'sepia');

	$effect(() => {
		const readerTheme = prefs.theme;
		if (!browser) return;
		if (readerTheme === 'light' || readerTheme === 'sepia') {
			document.documentElement.dataset.theme = 'light';
		} else if (readerTheme === 'dark') {
			document.documentElement.dataset.theme = 'dark';
		} else if (readerTheme === 'auto') {
			applyTheme('system');
		}
		return () => {
			applyTheme(getSavedTheme());
		};
	});

	const documentId = $derived(item.id);

	// Rebuild the source and progress saver only when the document changes; refreshed
	// item metadata (progress, favourite) must not reload the open book.
	$effect(() => {
		void documentId;
		if (browser) {
			untrack(() => initializeSource());
		}
	});

	$effect(() => {
		if (!browser) return;
		const savingDocumentId = documentId;
		const saver = createProgressSaver((body) =>
			apiSdk.updateProgress({
				path: { document_id: savingDocumentId },
				body
			})
		);
		progressSaver = saver;
		const handlePageHide = () => {
			void saver.flush();
		};
		window.addEventListener('pagehide', handlePageHide);
		return () => {
			window.removeEventListener('pagehide', handlePageHide);
			saver.destroy();
			if (progressSaver === saver) progressSaver = null;
		};
	});

	onDestroy(() => {
		source?.destroy();
	});

	async function initializeSource() {
		pageLoading = true;
		initError = null;

		try {
			const target = initialHighlights.find((h) => h.id === targetHighlightId)?.locator;
			const opened = await openBook(item, assets, target);
			source = opened?.source ?? null;
			currentIndex = opened?.index ?? 0;
			currentCharOffset = opened?.charOffset ?? 0;
		} catch {
			initError = $t('reader_error_load_book');
		} finally {
			pageLoading = false;
		}
	}

	function handleNavigate(index: number, fragment?: string) {
		mobileTocOpen = false;
		if (isPdf) {
			currentIndex = index;
			pdfScrollViewRef?.scrollToPage(index);
		} else {
			// Set active entry from TOC click — find matching entry
			const clickedEntry =
				toc.find((e) => e.index === index && e.fragment === fragment) ??
				toc.find((e) => e.index === index);
			if (clickedEntry) activeEntryId = clickedEntry.id;

			currentIndex = index;
			currentCharOffset = 0;
			epubScrollViewRef?.scrollToChapter(index, 0, fragment);
		}
	}

	function handleBookmarkNavigate(chapterId: string, offset: number) {
		mobileTocOpen = false;
		if (chapterId.startsWith('page:')) {
			const pageNum = parseInt(chapterId.slice(5), 10);
			if (!isNaN(pageNum) && pageNum > 0) {
				handleNavigate(pageNum - 1);
			}
			return;
		}
		const entry = toc.find((e) => e.id === chapterId);
		if (entry) {
			currentIndex = entry.index;
			currentCharOffset = offset;
			epubScrollViewRef?.scrollToChapter(entry.index, offset);
		}
	}

	function handlePrevChapter() {
		if (isPdf) {
			if (currentIndex > 0) {
				currentIndex = currentIndex - 1;
				pdfScrollViewRef?.scrollToPage(currentIndex);
			}
		} else {
			const idx = navigableEntries.findIndex((e) => e.index === currentIndex);
			const prev = idx > 0 ? navigableEntries[idx - 1] : undefined;
			if (prev) {
				handleNavigate(prev.index, prev.fragment);
			}
		}
	}

	function handleNextChapter() {
		if (isPdf) {
			if (currentIndex < metadata.totalChapters - 1) {
				currentIndex = currentIndex + 1;
				pdfScrollViewRef?.scrollToPage(currentIndex);
			}
		} else {
			const idx = navigableEntries.findIndex((e) => e.index === currentIndex);
			const next =
				idx >= 0 && idx < navigableEntries.length - 1 ? navigableEntries[idx + 1] : undefined;
			if (next) {
				handleNavigate(next.index, next.fragment);
			}
		}
	}

	function handlePdfPageChange(pageIndex: number) {
		currentIndex = pageIndex;
	}

	function handlePdfProgress(pct: number, pageIndex: number) {
		currentIndex = pageIndex;
		progress = pct;
		progressSaver?.update({
			progress_percent: pct,
			chapter_locator: `page:${pageIndex + 1}`,
			chapter_offset: 0
		});
	}

	function handleEpubChapterChange(index: number) {
		currentIndex = index;
	}

	function handleActiveEntryChange(entryId: string) {
		activeEntryId = entryId;
	}

	function handleEpubProgress(pct: number, chapterIndex: number, charOffset: number) {
		currentIndex = chapterIndex;
		currentCharOffset = charOffset;
		progress = pct;
		const entry = toc.find((e) => e.index === chapterIndex);
		progressSaver?.update({
			progress_percent: pct,
			chapter_locator: entry?.id ?? null,
			chapter_offset: charOffset
		});
	}

	function handleBack() {
		void progressSaver?.flush();
		if (backHref) {
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- backHref is captured from SvelteKit navigation state.
			goto(backHref);
		} else {
			goto(resolve('/library'));
		}
	}

	function handleAaClick() {
		showTypography = !showTypography;
	}

	const readingSpot: ReadingSpot = $derived({
		isPdf,
		pageIndex: currentIndex,
		chapterId: currentTocEntry?.id ?? '',
		charOffset: currentCharOffset
	});

	async function handleBookmarkCreate() {
		if (!source) return;
		const visibleText =
			chapterBodyEl?.textContent?.slice(currentCharOffset, currentCharOffset + 150) ?? '';
		await annotations.create({
			text_content: visibleText.trim() || 'Bookmark',
			color: 'bookmark',
			locator: bookmarkLocator(readingSpot, visibleText)
		});
	}

	async function handleHighlightCreate(selection: HighlightSelection) {
		await annotations.create({
			text_content: selection.text_content,
			color: selection.color,
			locator: highlightLocator(selection, readingSpot)
		});
	}

	function handleHighlightCreateForTag(selection: HighlightSelection): Promise<string | null> {
		return annotations.create({
			text_content: selection.text_content,
			color: selection.color,
			locator: epubHighlightLocator(selection, readingSpot)
		});
	}

	function handleEscape() {
		if (mobileTocOpen) {
			mobileTocOpen = false;
		} else if (compactDetailOpen) {
			compactDetailOpen = false;
		} else {
			handleBack();
		}
	}

	registerShortcuts(() => ({
		scope: 'reader',
		handlers: {
			reader_back: handleEscape,
			chapter_prev: handlePrevChapter,
			chapter_next: handleNextChapter
		}
	}));
</script>

<div class="book-reader" class:sepia-bg={sepiaActive}>
	{#if initError}
		<div class="book-error">
			<p>{initError}</p>
			<button type="button" class="error-back-btn" onclick={handleBack}
				>{$t('reader_return_to_library')}</button
			>
		</div>
	{:else}
		{#if source}
			<BookSidebarDock
				docked={sidebarOpen}
				bind:mobileOpen={mobileTocOpen}
				{source}
				{currentIndex}
				{activeEntryId}
				{progress}
				{highlights}
				activeTab={sidebarTab}
				onTabChange={(tab) => {
					sidebarTab = tab;
				}}
				onNavigate={handleNavigate}
				onBookmarkNavigate={handleBookmarkNavigate}
				thumbnailUrl={item.thumbnail_url}
				{textAvailable}
			/>
		{/if}

		<div class="book-main">
			<ReaderToolbar
				{item}
				{progress}
				bookMode
				subtitle={labels.subtitle}
				progressLabel={labels.progress}
				onBack={handleBack}
				bind:aaButtonEl
				onAaClick={handleAaClick}
				onBookmarkCreate={handleBookmarkCreate}
				detailPanelOpen={detailOpen && !hideDetailPanel}
				onDetailPanelToggle={toggleDetailPanel}
				onMenuClick={vp.isMobile && source ? () => (mobileTocOpen = true) : undefined}
				menuAriaLabel={$t('reader_open_contents')}
			/>
			<BookReaderNotices
				annotationError={annotations.error}
				onDismissAnnotationError={() => (annotations.error = null)}
				{textAvailable}
			/>

			<div class="reading-progress-bar">
				<div class="reading-progress-fill" style:width="{progress}%"></div>
			</div>

			{#if showTypography && aaButtonEl}
				<TypographyPopover
					anchorEl={aaButtonEl}
					onClose={() => {
						showTypography = false;
					}}
				/>
			{/if}

			<div class="content-area">
				{#if isPdf && source}
					<PdfScrollView
						bind:this={pdfScrollViewRef}
						{source}
						{highlights}
						{targetHighlightId}
						initialPage={currentIndex}
						onPageChange={handlePdfPageChange}
						onProgress={handlePdfProgress}
						bind:scrollContainerEl={pdfScrollContainerEl}
					/>
				{:else if !isPdf && source}
					<EpubScrollView
						bind:this={epubScrollViewRef}
						{source}
						{highlights}
						initialChapterIndex={currentIndex}
						initialCharOffset={currentCharOffset}
						onChapterChange={handleEpubChapterChange}
						onActiveEntryChange={handleActiveEntryChange}
						onProgress={handleEpubProgress}
						bind:scrollContainerEl={epubScrollContainerEl}
					/>
				{:else if pageLoading}
					<div class="book-page-loading">
						<span class="loading-text">{$t('common_loading')}</span>
					</div>
				{/if}

				{#if isPdf && pdfScrollContainerEl}
					<HighlightToolbar
						{highlights}
						articleBodyEl={pdfScrollContainerEl}
						pdfScrollMode
						onPdfHighlightCreate={handleHighlightCreate}
						onHighlightDelete={(id) => annotations.remove(id)}
						onHighlightColorChange={(id, color) => annotations.recolor(id, color)}
						onHighlightTagsChange={(id, tags) => annotations.retag(id, tags)}
						onHighlightCreateForTag={handleHighlightCreateForTag}
					/>
				{:else if !isPdf && epubScrollContainerEl}
					<HighlightToolbar
						{highlights}
						{targetHighlightId}
						articleBodyEl={epubScrollContainerEl}
						epubScrollMode
						onHighlightCreate={handleHighlightCreate}
						onHighlightDelete={(id) => annotations.remove(id)}
						onHighlightColorChange={(id, color) => annotations.recolor(id, color)}
						onHighlightTagsChange={(id, tags) => annotations.retag(id, tags)}
						onHighlightCreateForTag={handleHighlightCreateForTag}
					/>
				{/if}
			</div>

			<BookNavBar
				{toc}
				{currentIndex}
				totalChapters={metadata.totalChapters}
				onPrev={handlePrevChapter}
				onNext={handleNextChapter}
				{isPdf}
			/>
		</div>

		{#if source}
			<BookDetailDock
				{item}
				bookMetadata={metadata}
				{progress}
				{textAvailable}
				docked={detailPanelOpen && !hideDetailPanel}
				bind:compactOpen={compactDetailOpen}
			/>
		{/if}
	{/if}
</div>

<style>
	.book-reader {
		display: flex;
		width: 100%;
		height: 100vh;
		overflow: hidden;
		background: var(--bg-content);
		position: relative;
	}

	.book-reader.sepia-bg {
		background: #f5edda;
	}

	.book-main {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		overflow: hidden;
	}

	.reading-progress-bar {
		height: 2px;
		background: var(--border-primary);
		position: relative;
		z-index: 4;
		flex-shrink: 0;
	}

	.reading-progress-fill {
		height: 100%;
		background: var(--accent);
		border-radius: 0 1px 1px 0;
		transition: width 300ms ease;
	}

	.content-area {
		flex: 1;
		display: flex;
		flex-direction: column;
		overflow: hidden;
		position: relative;
	}

	.book-error {
		flex: 1;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 16px;
		width: 100%;
	}

	.book-error p {
		font-size: 14px;
		color: var(--text-secondary);
		font-family: var(--font-sans);
		margin: 0;
	}

	.error-back-btn {
		font-size: 13px;
		font-weight: 500;
		color: var(--accent);
		background: none;
		border: 1px solid var(--border-primary);
		border-radius: 980px;
		padding: 8px 20px;
		cursor: pointer;
		font-family: var(--font-sans);
		transition: background 120ms ease;
	}

	.error-back-btn:hover {
		background: var(--fill-hover);
	}
</style>
