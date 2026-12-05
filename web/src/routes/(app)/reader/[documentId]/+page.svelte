<script lang="ts">
	import { browser } from '$app/environment';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { onDestroy, untrack } from 'svelte';
	import * as apiSdk from '$lib/api';
	import type { DocumentListEntry, DocumentReaderAssetResponse } from '$lib/api';
	import BookReader from '$lib/components/reader/book/BookReader.svelte';
	import { createPdfSource, type BookSource } from '$lib/components/reader/book/book-source';
	import { createProgressSaver } from '$lib/components/reader/progress-saver';
	import type { ViewTab } from '$lib/components/reader/ViewTabs.svelte';
	import LibraryShell from '$lib/components/library/LibraryShell.svelte';
	import LibrarySidebar from '$lib/components/library/LibrarySidebar.svelte';
	import { getLibrary } from '$lib/stores/library.svelte';
	import { getReaderPreferences } from '$lib/stores/reader-preferences.svelte';
	import { getViewport } from '$lib/stores/viewport.svelte';
	import { registerShortcuts } from '$lib/shortcuts/registry.svelte';
	import { applyTheme, getSavedTheme } from '$lib/styles/theme';
	import { t } from '$lib/i18n';
	import { setDocumentTitle } from '$lib/stores/page-title.svelte';
	import AiFailureNotice from './components/AiFailureNotice.svelte';
	import ReaderErrorState from './components/ReaderErrorState.svelte';
	import ReaderCompactDetail from './components/ReaderCompactDetail.svelte';
	import ReaderLoadingState from './components/ReaderLoadingState.svelte';
	import ReaderMainPane from './components/ReaderMainPane.svelte';
	import {
		READER_ASSET_KIND_BY_TAB,
		revokeReaderAssetUrls,
		shouldLoadReaderAsset
	} from './reader-assets';
	import { ReaderFocusModeController } from './reader-focus-mode.svelte';
	import {
		ReaderHighlightsController,
		type ReaderHighlightInput
	} from './reader-highlight-list.svelte';
	import { ReaderMilaFailureController } from './reader-mila-failure.svelte';
	import { subscribeReaderRealtime } from './reader-realtime';
	import { ReaderChromeController } from './reader-chrome.svelte';
	import {
		READER_VIEW_TABS,
		computeArticlePdfInitialPage,
		computeAvailableReaderTabs,
		isBookReaderItem,
		isReaderContentReady,
		isReaderPreparationReady,
		isTranscriptUnavailableVideo,
		isSavedToLibrary,
		readerFailurePresentation,
		shouldReprocessReaderPreparation
	} from './reader-page-model';
	import { createReaderPollController } from './reader-poll';
	import { ReaderRetryController } from './reader-retry.svelte';
	import { createTocStore } from './toc-store.svelte';

	const prefs = getReaderPreferences();
	const lib = getLibrary();
	const vp = getViewport();
	const documentId = $derived(page.params.documentId ?? '');
	const targetHighlightId = $derived(page.url.searchParams.get('highlight'));

	let item = $state<DocumentListEntry | null>(null);
	let assets = $state<DocumentReaderAssetResponse[]>([]);
	let loading = $state(true);
	let error = $state<string | null>(null);
	const readerHighlights = new ReaderHighlightsController(() => documentId);
	const milaFailure = new ReaderMilaFailureController();
	const focusMode = new ReaderFocusModeController();
	const readerRetry = new ReaderRetryController((key, options) => $t(key, options));
	const showReaderRetry = $derived(
		readerRetry.pollVisible || shouldReprocessReaderPreparation(item, assets)
	);

	let activeTab = $state<ViewTab>('reader');
	let progress = $state(0);
	let progressSaver = $state<ReturnType<typeof createProgressSaver> | null>(null);
	let readerHtmlContent = $state<string>('');
	let assetUrls = $state<Partial<Record<ViewTab, string>>>({});
	const readerChrome = new ReaderChromeController();

	// Gate on the route param: state survives reader-to-reader navigation, so the previous
	// document must not title the new URL.
	setDocumentTitle(() => (item && item.id === documentId ? item.title : null));

	let tocStore = $state<ReturnType<typeof createTocStore> | null>(null);
	// Books and PDFs take their outline from the source file; the article ToC
	// endpoint reports them as pending forever, so polling it is wasted work.
	const articleTocDocumentId = $derived(item && !isBookReaderItem(item) ? item.id : null);
	$effect(() => {
		const id = articleTocDocumentId;
		if (!browser || !id) {
			tocStore = null;
			return;
		}
		const store = createTocStore(id);
		tocStore = store;
		store.start();
		return () => store.stop();
	});

	const tocEntries = $derived(
		tocStore && tocStore.state.kind === 'ready' ? tocStore.state.entries : []
	);

	let aaButtonEl = $state<HTMLButtonElement | undefined>(undefined);
	let readerArticleBodyEl = $state<HTMLDivElement | undefined>(undefined);
	let showTypography = $state(false);

	const detailOpen = $derived(readerChrome.detailOpen(vp.isCompact));

	let articlePdfSource = $state<BookSource | null>(null);
	let articlePdfLoading = $state(false);

	let ttsOpen = $state(false);
	let savingToLibrary = $state(false);

	let loadEpoch = 0;
	const readerPoll = createReaderPollController({
		canPoll: () => browser,
		onPoll: () => void loadData({ silent: true }),
		onRetryVisibleChange: (visible) => {
			readerRetry.pollVisible = visible;
		}
	});
	const libItems = $derived(lib.items);
	const currentIndex = $derived(libItems.findIndex((candidate) => candidate.id === documentId));
	const hasPrev = $derived(currentIndex > 0);
	const hasNext = $derived(currentIndex >= 0 && currentIndex < libItems.length - 1);
	const isBookItem = $derived(isBookReaderItem(item));
	const readableReady = $derived(isReaderContentReady(item, assets));
	const readerFailure = $derived(readerFailurePresentation($t, assets));
	const transcriptUnavailable = $derived(isTranscriptUnavailableVideo(item, assets));
	$effect(() => {
		if (transcriptUnavailable) ttsOpen = false;
	});
	const savedToLibrary = $derived(isSavedToLibrary(item));
	const availableTabs = $derived(computeAvailableReaderTabs(assets));
	const resolvedActiveTab = $derived(
		availableTabs.includes(activeTab) ? activeTab : (availableTabs[0] ?? activeTab)
	);
	const articlePdfInitialPage = $derived(
		computeArticlePdfInitialPage(
			articlePdfSource?.metadata.totalChapters,
			item?.chapter_locator,
			progress
		)
	);
	const sepiaActive = $derived(prefs.theme === 'sepia');
	function handlePrev() {
		if (!hasPrev) return;
		void progressSaver?.flush();
		const prev = libItems[currentIndex - 1];
		if (prev) goto(resolve('/(app)/reader/[documentId]', { documentId: prev.id }));
	}

	function handleNext() {
		if (!hasNext) return;
		void progressSaver?.flush();
		const next = libItems[currentIndex + 1];
		if (next) goto(resolve('/(app)/reader/[documentId]', { documentId: next.id }));
	}
	async function handleBookmark() {
		if (!item) return;
		try {
			const { data } = await apiSdk.toggleFavorite({ path: { document_id: documentId } });
			if (data) item = data;
		} catch {
			// Ignore.
		}
	}
	async function handleSaveToLibrary() {
		if (!item?.url || savingToLibrary) return;
		savingToLibrary = true;
		try {
			const { data } = await apiSdk.createDocumentEntry({
				body: {
					url: item.url,
					title: item.title,
					item_type: item.document_type
				}
			});
			if (data) {
				item = data;
				lib.updateItemInList(data);
			} else {
				await loadData({ silent: true });
			}
		} finally {
			savingToLibrary = false;
		}
	}

	async function loadData(options: { silent?: boolean } = {}) {
		const requestedDocumentId = documentId;
		const requestedLoadEpoch = ++loadEpoch;
		const isCurrentLoad = () =>
			requestedDocumentId === documentId && requestedLoadEpoch === loadEpoch;
		if (!options.silent) {
			loading = true;
			readerPoll.reset();
		}
		error = null;
		try {
			const [itemRes, assetsRes, highlightsRes] = await Promise.all([
				apiSdk.getDocumentEntry({ path: { document_id: requestedDocumentId } }),
				apiSdk.listAssets({ path: { document_id: requestedDocumentId } }),
				apiSdk.listHighlights({ path: { document_id: requestedDocumentId } })
			]);
			if (!isCurrentLoad()) return;
			if (itemRes.data) {
				item = itemRes.data;
				progress = item.progress_percent ?? 0;
			}
			if (assetsRes.data) {
				assets = assetsRes.data.data;
			}
			readerRetry.error = null;
			if (highlightsRes.data) {
				readerHighlights.items = highlightsRes.data.highlights;
			}
			const ready = isReaderPreparationReady(itemRes.data ?? null, assetsRes.data?.data ?? []);
			readerRetry.onPreparationReady(ready);
			readerPoll.schedule(ready);
		} catch {
			if (!isCurrentLoad()) return;
			if (options.silent) {
				// A transient poll failure must not strand the reader on the spinner: keep polling
				// so it recovers once preparation finishes (or the network blip clears).
				readerPoll.schedule(false);
			} else {
				error = $t('reader_error_load_item');
			}
		} finally {
			if (isCurrentLoad()) loading = false;
		}
	}

	async function retryReader() {
		await readerRetry.submit({
			documentId,
			item,
			assets,
			onRetryPolling: () => readerPoll.retry()
		});
	}

	onDestroy(() => {
		readerRetry.destroy();
		readerHighlights.destroy();
		readerPoll.destroy();
		revokeReaderAssetUrls(assetUrls);
		articlePdfSource?.destroy();
		articlePdfSource = null;
	});

	$effect(() => {
		if (browser && documentId) {
			const tabParam = untrack(() => page.url.searchParams.get('tab')) as ViewTab | null;
			if (tabParam && READER_VIEW_TABS.includes(tabParam)) {
				activeTab = tabParam;
			}
			loadData();
		}
	});

	$effect(() => {
		if (!browser || !documentId) return;
		const saver = createProgressSaver((body) =>
			apiSdk.updateProgress({
				path: { document_id: documentId },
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

	$effect(() => {
		if (!browser || !documentId) return;
		return subscribeReaderRealtime(documentId, {
			onHighlightsChanged: () => readerHighlights.scheduleReload(),
			onAiCompleted: (completion) => {
				milaFailure.resolve(completion.action);
				void loadData({ silent: true });
			},
			onAiFailed: (failure) => {
				milaFailure.report(failure);
				void loadData({ silent: true });
			}
		});
	});

	$effect(() => {
		const pdfUrl = assetUrls.pdf;
		if (!pdfUrl || articlePdfSource || articlePdfLoading) return;
		articlePdfLoading = true;
		createPdfSource(pdfUrl, { title: item?.title, author: item?.author }).then(
			(source) => {
				articlePdfSource = source;
				articlePdfLoading = false;
			},
			() => {
				articlePdfLoading = false;
			}
		);
	});

	async function loadAssetContent(tab: ViewTab) {
		if (!shouldLoadReaderAsset(tab, readerHtmlContent, assetUrls)) return;
		try {
			if (tab === 'reader') {
				const { data } = await apiSdk.streamAsset({
					path: { document_id: documentId, asset_kind: READER_ASSET_KIND_BY_TAB[tab] },
					parseAs: 'text'
				});
				if (data) {
					readerHtmlContent = data;
				}
			} else {
				const { data } = await apiSdk.streamAsset({
					path: { document_id: documentId, asset_kind: READER_ASSET_KIND_BY_TAB[tab] },
					parseAs: 'blob'
				});
				if (data) {
					assetUrls = { ...assetUrls, [tab]: URL.createObjectURL(data) };
				}
			}
		} catch {
			// Asset loading failed gracefully.
		}
	}

	$effect(() => {
		if (browser && !isBookItem && availableTabs.includes(resolvedActiveTab)) {
			loadAssetContent(resolvedActiveTab);
		}
	});

	function handleProgressScroll(percent: number) {
		progress = percent;
		progressSaver?.update({ progress_percent: percent });
	}

	function handleArticlePdfProgress(percent: number, pageIndex: number) {
		progress = percent;
		progressSaver?.update({
			progress_percent: percent,
			chapter_locator: `page:${pageIndex + 1}`,
			chapter_offset: 0
		});
	}

	function handleBack() {
		void progressSaver?.flush();
		if (readerChrome.backHref) {
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- backHref is captured from SvelteKit navigation state.
			goto(readerChrome.backHref);
		} else {
			goto(resolve('/library'));
		}
	}

	// BookReader registers its own reader layer for escape and the chapter arrows.
	registerShortcuts(() => ({
		scope: 'reader',
		handlers: isBookItem
			? { next_document: handleNext, prev_document: handlePrev }
			: {
					reader_back: handleBack,
					focus_toggle: () => focusMode.toggle(progress),
					next_document: handleNext,
					prev_document: handlePrev
				}
	}));

	async function handleHighlightCreate(data: ReaderHighlightInput) {
		if (await readerHighlights.create(data)) focusMode.recordHighlight();
	}

	$effect(() => {
		void documentId;
		untrack(() => {
			ttsOpen = false;
			milaFailure.clear();
			readerRetry.reset();
		});
	});

	$effect(() => {
		if (isBookItem) return;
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
</script>

{#if milaFailure.failure}
	<AiFailureNotice
		failure={milaFailure.failure}
		status={milaFailure.retryStatus}
		onRetry={() => void milaFailure.retry()}
		onDismiss={() => milaFailure.clear()}
	/>
{/if}

{#if loading}
	<ReaderLoadingState />
{:else if error || !item}
	<ReaderErrorState message={error ?? $t('reader_item_not_found')} onBack={handleBack} />
{:else if isBookItem}
	<BookReader {item} {assets} highlights={readerHighlights.items} {targetHighlightId} />
{:else}
	{#snippet sidebar()}
		<LibrarySidebar />
	{/snippet}

	{#snippet content()}
		{#if item}
			<ReaderMainPane
				{documentId}
				{item}
				{progress}
				{sepiaActive}
				{hasPrev}
				{hasNext}
				bind:aaButtonEl
				bind:readerArticleBodyEl
				{tocEntries}
				activeTab={resolvedActiveTab}
				{availableTabs}
				{ttsOpen}
				{showTypography}
				showDetailPanel={detailOpen}
				{savedToLibrary}
				{savingToLibrary}
				{readableReady}
				{readerFailure}
				{showReaderRetry}
				readerRetryError={readerRetry.error}
				readerRetryStatus={readerRetry.status}
				readerRetryOutcome={readerRetry.outcome}
				readerRetryLabel={readerRetry.label}
				readerRetryDisabled={readerRetry.disabled}
				{transcriptUnavailable}
				{assetUrls}
				{readerHtmlContent}
				highlights={readerHighlights.items}
				{targetHighlightId}
				{articlePdfSource}
				{articlePdfInitialPage}
				focusModeState={focusMode.state}
				focusStartProgress={focusMode.startProgress}
				focusHighlightsCreated={focusMode.highlightsCreated}
				onBack={handleBack}
				onPrev={handlePrev}
				onNext={handleNext}
				onAaClick={() => (showTypography = !showTypography)}
				onBookmark={savedToLibrary ? handleBookmark : undefined}
				onSaveToLibrary={item.url && !savedToLibrary ? handleSaveToLibrary : undefined}
				onDetailPanelToggle={() => readerChrome.toggleDetailPanel(vp.isCompact)}
				onMenuClick={vp.isMobile ? () => vp.openMobileNav() : undefined}
				onTabChange={(tab) => {
					void progressSaver?.flush();
					activeTab = tab;
				}}
				onTtsToggle={resolvedActiveTab === 'reader' && readableReady && !transcriptUnavailable
					? () => (ttsOpen = !ttsOpen)
					: undefined}
				onRetryReader={retryReader}
				onProgressScroll={handleProgressScroll}
				onArticlePdfProgress={handleArticlePdfProgress}
				onHighlightCreate={handleHighlightCreate}
				onHighlightDelete={(id) => readerHighlights.remove(id)}
				onHighlightColorChange={(id, color) => readerHighlights.changeColor(id, color)}
				onHighlightTagsChange={(id, tags) => readerHighlights.setTags(id, tags)}
				onHighlightCreateForTag={(data) => readerHighlights.create(data)}
				onTypographyClose={() => (showTypography = false)}
				onFocusStart={() => (focusMode.state = 'active')}
				onFocusPause={() => (focusMode.state = 'paused')}
				onFocusResume={() => (focusMode.state = 'active')}
				onFocusComplete={() => (focusMode.state = 'completed')}
				onFocusExit={() => (focusMode.state = 'idle')}
			/>

			<ReaderCompactDetail
				{item}
				isCompact={vp.isCompact}
				isMobile={vp.isMobile}
				compactDetailOpen={readerChrome.compactDetailOpen}
				showDetailPanel={detailOpen}
				chatAvailable={!transcriptUnavailable}
				onClose={() => (readerChrome.compactDetailOpen = false)}
			/>
		{/if}
	{/snippet}

	<LibraryShell {sidebar} {content} />
{/if}
