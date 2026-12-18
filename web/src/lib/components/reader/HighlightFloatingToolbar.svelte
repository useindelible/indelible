<script lang="ts">
	import { HIGHLIGHT_COLOR_LABEL_KEYS, type HighlightColorOption } from './highlight-toolbar-model';
	import { placeFloating, type Box, type Size } from './floating-position';
	import { t } from '$lib/i18n';

	interface Props {
		/** The selection, in the space of the toolbar's positioned parent. */
		anchor: Box;
		/** The reading area, in the same space. */
		bounds: Box;
		colors: HighlightColorOption[];
		showTagAction: boolean;
		onColorClick: (color: string) => void;
		onCopy: () => void;
		onTag: () => void;
		onNote?: () => void;
		onToolbarMount?: (node: HTMLDivElement | undefined) => void;
	}

	let {
		anchor,
		bounds,
		colors,
		showTagAction,
		onColorClick,
		onCopy,
		onTag,
		onNote,
		onToolbarMount
	}: Props = $props();

	let toolbarEl = $state<HTMLDivElement | undefined>(undefined);
	let size = $state<Size | null>(null);
	const maxWidth = $derived(bounds.right - bounds.left - 16);
	const position = $derived(size ? placeFloating(anchor, size, bounds) : null);

	$effect(() => {
		if (!toolbarEl || maxWidth <= 0) return;
		size = { width: toolbarEl.offsetWidth, height: toolbarEl.offsetHeight };
	});

	$effect(() => {
		onToolbarMount?.(toolbarEl);
	});

	function colorLabel(name: string): string {
		const key = HIGHLIGHT_COLOR_LABEL_KEYS[name];
		return key ? $t(key) : name;
	}
</script>

<div
	class="highlight-toolbar"
	bind:this={toolbarEl}
	style:left="{position?.left ?? 0}px"
	style:top="{position?.top ?? 0}px"
	style:max-width="{maxWidth}px"
	style:visibility={position ? null : 'hidden'}
>
	{#each colors as color (color.name)}
		<button
			type="button"
			class="hl-color-btn"
			style:background={color.hex}
			aria-label={$t('reader_highlight_color', {
				values: {
					color: colorLabel(color.name)
				}
			})}
			onclick={() => onColorClick(color.name)}
		></button>
	{/each}
	<div class="hl-divider"></div>
	<button type="button" class="hl-action-btn" onclick={onCopy}> {$t('common_copy')} </button>
	{#if showTagAction}
		<button type="button" class="hl-action-btn hl-tag-btn" onclick={onTag}>
			<svg
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="2"
				stroke-linecap="round"
				stroke-linejoin="round"
				><path
					d="M20.59 13.41l-7.17 7.17a2 2 0 01-2.83 0L2 12V2h10l8.59 8.59a2 2 0 010 2.82z"
				/><line x1="7" y1="7" x2="7.01" y2="7" /></svg
			>
			{$t('common_tags')}
		</button>
	{/if}
	<button type="button" class="hl-action-btn" onclick={() => onNote?.()}
		>{$t('library_notebook_note')}</button
	>
</div>

<style>
	.highlight-toolbar {
		position: absolute;
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		padding: 6px 10px;
		background: var(--bg-elevated);
		backdrop-filter: blur(20px) saturate(180%);
		-webkit-backdrop-filter: blur(20px) saturate(180%);
		border-radius: 10px;
		box-shadow: var(--shadow-3);
		z-index: 20;
	}

	.hl-color-btn {
		width: 22px;
		height: 22px;
		border-radius: 50%;
		cursor: pointer;
		border: 2px solid transparent;
		transition: transform 150ms ease;
		padding: 0;
	}

	.hl-color-btn:hover {
		transform: scale(1.15);
	}

	.hl-divider {
		width: 0.5px;
		height: 20px;
		background: var(--border-secondary);
		margin: 0 2px;
	}

	.hl-action-btn {
		padding: 4px 10px;
		border-radius: 6px;
		font-size: 12px;
		font-weight: 500;
		color: var(--text-primary);
		cursor: pointer;
		transition: background 120ms ease;
		letter-spacing: -0.005em;
		white-space: nowrap;
		border: none;
		background: transparent;
		font-family: var(--font-sans);
	}

	.hl-action-btn:hover {
		background: var(--fill-hover);
	}

	.hl-tag-btn {
		display: flex;
		align-items: center;
		gap: 4px;
	}

	.hl-tag-btn svg {
		width: 12px;
		height: 12px;
		flex-shrink: 0;
	}
</style>
