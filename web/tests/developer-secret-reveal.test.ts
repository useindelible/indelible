import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';

const pageState = vi.hoisted(() => ({
	url: new URL('http://localhost/preferences/developer')
}));

const tokenApi = vi.hoisted(() => ({
	createApiToken: vi.fn(),
	loadApiTokens: vi.fn(),
	revokeApiToken: vi.fn()
}));

const webhookApi = vi.hoisted(() => ({
	createWebhookEndpoint: vi.fn(),
	deleteWebhookEndpoint: vi.fn(),
	listWebhookDeliveries: vi.fn(),
	listWebhookEndpoints: vi.fn(),
	rotateWebhookSecret: vi.fn(),
	testWebhookEndpoint: vi.fn(),
	updateWebhookEndpoint: vi.fn()
}));

const serverApi = vi.hoisted(() => ({ loadServerCapabilities: vi.fn() }));

vi.mock('$app/state', () => ({ page: pageState }));
vi.mock('$lib/api/server', () => serverApi);
vi.mock('$lib/api/tokens', () => tokenApi);
vi.mock('$lib/api/webhooks', async (importOriginal) => ({
	...(await importOriginal<typeof import('$lib/api/webhooks')>()),
	...webhookApi
}));

import DeveloperPage from '../src/routes/(app)/preferences/developer/+page.svelte';

const scrollIntoView = vi.fn();
const originalScrollIntoView = Element.prototype.scrollIntoView;
const originalMatchMedia = window.matchMedia;

function preferReducedMotion(reduce: boolean) {
	window.matchMedia = vi.fn((query: string) => ({
		matches: reduce && query.includes('prefers-reduced-motion: reduce'),
		media: query,
		onchange: null,
		addEventListener: vi.fn(),
		removeEventListener: vi.fn(),
		addListener: vi.fn(),
		removeListener: vi.fn(),
		dispatchEvent: vi.fn()
	})) as unknown as typeof window.matchMedia;
}

async function createMcpToken() {
	render(DeveloperPage);
	await fireEvent.click(await screen.findByRole('button', { name: 'Read-only token' }));
	const form = within(screen.getByPlaceholderText('e.g. Personal MacBook').closest('.issue-form')!);
	await fireEvent.click(form.getByRole('button', { name: 'Create token' }));
	return screen.findByRole('region', { name: /Token created/ });
}

describe('a secret shown once', () => {
	beforeEach(() => {
		vi.clearAllMocks();
		Element.prototype.scrollIntoView = scrollIntoView;
		preferReducedMotion(false);
		tokenApi.loadApiTokens.mockResolvedValue({ success: true, data: [] });
		tokenApi.createApiToken.mockResolvedValue({
			success: true,
			data: { raw_token: 'ind_secret_value' }
		});
		webhookApi.listWebhookEndpoints.mockResolvedValue([]);
		serverApi.loadServerCapabilities.mockResolvedValue(['mcp']);
	});

	afterEach(() => {
		Element.prototype.scrollIntoView = originalScrollIntoView;
		window.matchMedia = originalMatchMedia;
	});

	it('moves focus to the new token and scrolls it into view', async () => {
		const card = await createMcpToken();
		await waitFor(() => expect(document.activeElement).toBe(card));
		expect(card.getAttribute('aria-describedby')).toBeTruthy();
		await waitFor(() =>
			expect(scrollIntoView).toHaveBeenCalledWith({ block: 'nearest', behavior: 'smooth' })
		);
		expect(scrollIntoView.mock.contexts.at(-1)).toBe(card);
	});

	it('jumps instead of gliding when the user prefers less motion', async () => {
		preferReducedMotion(true);
		await createMcpToken();
		await waitFor(() =>
			expect(scrollIntoView).toHaveBeenCalledWith({ block: 'nearest', behavior: 'auto' })
		);
	});

	it('returns focus to the token trigger when the token is dismissed', async () => {
		const card = await createMcpToken();
		await fireEvent.click(within(card).getByRole('button', { name: 'Dismiss' }));
		expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Issue token' }));
	});

	it('moves focus to a new webhook signing secret', async () => {
		webhookApi.createWebhookEndpoint.mockResolvedValue({
			name: 'Inbox',
			raw_secret: 'whsec_value'
		});
		render(DeveloperPage);
		await fireEvent.click(await screen.findByRole('button', { name: 'Add endpoint' }));
		await fireEvent.input(screen.getByPlaceholderText('https://example.com/hooks/indelible'), {
			target: { value: 'https://example.com/hook' }
		});
		const firstEvent = document.querySelector<HTMLButtonElement>('.event-check')!;
		await fireEvent.click(firstEvent);
		await fireEvent.click(screen.getByRole('button', { name: 'Create endpoint' }));
		const card = await screen.findByRole('region', { name: /Signing secret ready/ });
		await waitFor(() => expect(document.activeElement).toBe(card));
		await waitFor(() => expect(scrollIntoView.mock.contexts).toContain(card));
	});
});
