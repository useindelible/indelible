<script lang="ts">
	import { t } from '$lib/i18n';

	interface Props {
		annotationError: string | null;
		onDismissAnnotationError: () => void;
		textAvailable: boolean;
	}

	let { annotationError, onDismissAnnotationError, textAvailable }: Props = $props();
</script>

{#if annotationError}
	<div class="annotation-error" role="alert">
		<span>{annotationError}</span>
		<button
			type="button"
			aria-label={$t('reader_dismiss_annotation_error')}
			onclick={onDismissAnnotationError}
		>
			&times;
		</button>
	</div>
{/if}
{#if !textAvailable}
	<div class="image-only-pdf-note" role="status">
		<strong>{$t('reader_pdf_no_searchable_text')}</strong>
		<span>{$t('reader_pdf_image_only_description')}</span>
	</div>
{/if}

<style>
	.annotation-error {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 8px 14px;
		border-bottom: 1px solid var(--border-primary);
		background: var(--bg-secondary);
		color: var(--text-primary);
		font-size: 13px;
		font-family: var(--font-sans);
		flex-shrink: 0;
	}

	.annotation-error button {
		border: 0;
		background: transparent;
		color: var(--text-secondary);
		font: inherit;
		font-size: 18px;
		line-height: 1;
		cursor: pointer;
	}

	.image-only-pdf-note {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 8px;
		padding: 8px 14px;
		border-bottom: 1px solid var(--border-primary);
		background: var(--bg-secondary);
		color: var(--text-secondary);
		font-size: 12px;
		font-family: var(--font-sans);
		line-height: 1.4;
		flex-shrink: 0;
	}

	.image-only-pdf-note strong {
		color: var(--text-primary);
		font-weight: 600;
		white-space: nowrap;
	}
</style>
