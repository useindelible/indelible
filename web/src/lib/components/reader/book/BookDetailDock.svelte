<script lang="ts">
	import type { DocumentListEntry } from '$lib/api';
	import type { BookMetadata } from './book-source';
	import BookDetailPanel from './BookDetailPanel.svelte';
	import { getViewport } from '$lib/stores/viewport.svelte';
	import { t } from '$lib/i18n';

	interface Props {
		item: DocumentListEntry;
		bookMetadata: BookMetadata;
		progress: number;
		textAvailable: boolean;
		/** Whether the panel is docked beside the book on wide screens. */
		docked: boolean;
		/** Whether the slide-over or full-screen panel is open on compact screens. */
		compactOpen: boolean;
	}

	let {
		item,
		bookMetadata,
		progress,
		textAvailable,
		docked,
		compactOpen = $bindable()
	}: Props = $props();

	const vp = getViewport();
</script>

<!-- Compact widths can't dock the info panel beside the book, so it becomes a slide-over
     (tablet) or a full-screen view (mobile). -->
{#if vp.isCompact}
	{#if compactOpen}
		{#if vp.isMobile}
			<div class="m-detail">
				<div class="m-detailbar">
					<button
						type="button"
						class="m-back"
						onclick={() => (compactOpen = false)}
						aria-label={$t('reader_back_to_book')}
					>
						<svg
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2"
							stroke-linecap="round"
							stroke-linejoin="round"
							aria-hidden="true"
						>
							<polyline points="15 18 9 12 15 6" />
						</svg>
					</button>
					<span class="m-dtitle">{item.title}</span>
				</div>
				<BookDetailPanel {item} {bookMetadata} {progress} {textAvailable} />
			</div>
		{:else}
			<!-- svelte-ignore a11y_click_events_have_key_events -->
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div class="detail-scrim" onclick={() => (compactOpen = false)}></div>
			<div class="detail-overlay">
				<BookDetailPanel {item} {bookMetadata} {progress} {textAvailable} />
			</div>
		{/if}
	{/if}
{:else if docked}
	<BookDetailPanel {item} {bookMetadata} {progress} {textAvailable} />
{/if}

<style>
	.detail-scrim {
		position: absolute;
		inset: 0;
		background: rgba(0, 0, 0, 0.1);
		z-index: 20;
	}

	/* Opaque surface: the docked panel's vibrancy blur would let the book bleed
	   through when it floats above it. */
	.detail-overlay {
		position: absolute;
		top: 0;
		right: 0;
		bottom: 0;
		width: 340px;
		z-index: 21;
		display: flex;
		background: var(--bg-elevated);
		box-shadow: -18px 0 56px rgba(0, 0, 0, 0.18);
	}

	.detail-overlay > :global(.right-panel) {
		width: 100%;
		min-width: 0;
		background: var(--bg-elevated);
		backdrop-filter: none;
		-webkit-backdrop-filter: none;
	}

	.m-detail {
		position: absolute;
		inset: 0;
		z-index: 21;
		display: flex;
		flex-direction: column;
		background: var(--bg-content);
	}

	.m-detailbar {
		height: 52px;
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 0 8px;
		border-bottom: 0.5px solid var(--border-primary);
		flex-shrink: 0;
		background: var(--bg-content);
	}

	.m-back {
		width: 34px;
		height: 34px;
		display: flex;
		align-items: center;
		justify-content: center;
		border-radius: var(--radius-sm);
		border: none;
		background: transparent;
		color: var(--text-secondary);
		cursor: pointer;
		flex-shrink: 0;
	}

	.m-back:hover {
		background: var(--fill-hover);
	}

	.m-back svg {
		width: 20px;
		height: 20px;
	}

	.m-dtitle {
		font-size: 15px;
		font-weight: 600;
		letter-spacing: -0.01em;
		color: var(--text-primary);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}

	.m-detail > :global(.right-panel) {
		width: 100%;
		min-width: 0;
		flex: 1;
		border-left: none;
		background: var(--bg-content);
		backdrop-filter: none;
		-webkit-backdrop-filter: none;
	}
</style>
