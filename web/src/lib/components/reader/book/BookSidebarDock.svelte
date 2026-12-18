<script lang="ts">
	import type { ComponentProps } from 'svelte';
	import BookSidebar from './BookSidebar.svelte';
	import { getViewport } from '$lib/stores/viewport.svelte';

	type Props = ComponentProps<typeof BookSidebar> & {
		/** Whether the sidebar is docked beside the book on wider screens. */
		docked: boolean;
		/** Whether the contents drawer is open on mobile. */
		mobileOpen: boolean;
	};

	let { docked, mobileOpen = $bindable(), ...sidebar }: Props = $props();

	const vp = getViewport();
</script>

{#if vp.isMobile}
	{#if mobileOpen}
		<!-- svelte-ignore a11y_click_events_have_key_events -->
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<div class="toc-scrim" onclick={() => (mobileOpen = false)}></div>
		<div class="toc-drawer">
			<BookSidebar {...sidebar} />
		</div>
	{/if}
{:else if docked}
	<BookSidebar {...sidebar} />
{/if}

<style>
	.toc-scrim {
		position: absolute;
		inset: 0;
		background: var(--overlay-backdrop, rgba(0, 0, 0, 0.34));
		z-index: 30;
	}

	.toc-drawer {
		position: absolute;
		top: 0;
		left: 0;
		bottom: 0;
		width: 300px;
		z-index: 31;
		display: flex;
		box-shadow: 18px 0 56px rgba(0, 0, 0, 0.28);
	}

	.toc-drawer > :global(.left-panel) {
		width: 100%;
		min-width: 0;
	}
</style>
