import { describe, expect, it } from 'vitest';

import { ReaderFocusModeController } from './reader-focus-mode.svelte';

describe('ReaderFocusModeController', () => {
	it('starts a session from the current progress and counts only active highlights', () => {
		const focus = new ReaderFocusModeController();

		focus.toggle(42);
		expect(focus.state).toBe('selecting');
		expect(focus.startProgress).toBe(42);

		focus.recordHighlight();
		focus.state = 'active';
		focus.recordHighlight();
		focus.recordHighlight();
		expect(focus.highlightsCreated).toBe(2);

		focus.toggle(60);
		expect(focus.state).toBe('completed');
		focus.toggle(60);
		expect(focus.state).toBe('idle');
	});

	it('cancels selection and resets the count on the next session', () => {
		const focus = new ReaderFocusModeController();
		focus.toggle(10);
		focus.state = 'active';
		focus.recordHighlight();

		focus.toggle(20);
		focus.toggle(20);
		focus.toggle(30);

		expect(focus.state).toBe('selecting');
		expect(focus.highlightsCreated).toBe(0);
		expect(focus.startProgress).toBe(30);

		focus.toggle(30);
		expect(focus.state).toBe('idle');
	});
});
