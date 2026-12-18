/**
 * Moves focus to a card that just appeared and scrolls it into view. The scroll waits
 * for running CSS transitions, because the form collapsing above the card moves it
 * while the transition plays.
 */
export async function revealIntoView(node: HTMLElement): Promise<void> {
	node.focus({ preventScroll: true });
	await Promise.allSettled(runningTransitions(node.ownerDocument).map((t) => t.finished));
	if (!node.isConnected) return;
	const reduceMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
	node.scrollIntoView({ block: 'nearest', behavior: reduceMotion ? 'auto' : 'smooth' });
}

function runningTransitions(doc: Document): Animation[] {
	if (typeof doc.getAnimations !== 'function') return [];
	return doc.getAnimations().filter((animation) => 'transitionProperty' in animation);
}
