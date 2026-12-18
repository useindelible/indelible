import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, screen, within } from '@testing-library/svelte';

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

const NARROW_LAYOUT = 'table, thead, tbody, tr, th, td { display: grid; }';

function token(id: string, name: string) {
	return {
		id,
		object: 'api_token',
		name,
		prefix: `ind_${id}`,
		permissions: ['library:read'],
		created_at: '2026-08-01T00:00:00Z',
		last_used_at: null,
		expires_at: null
	};
}

async function tokenTable() {
	render(DeveloperPage);
	return screen.findByRole('table');
}

// Narrow cards lay the token table out as a grid. Browsers that read a table's meaning
// from its display would then drop it, so every part names its role itself.
function expectExplicitRoles(table: HTMLElement) {
	const expected: Record<string, string> = {
		TABLE: 'table',
		THEAD: 'rowgroup',
		TBODY: 'rowgroup',
		TR: 'row',
		TH: 'columnheader',
		TD: 'cell'
	};
	for (const element of [table, ...table.querySelectorAll('*')]) {
		const role = expected[element.tagName];
		if (role) expect(element.getAttribute('role'), element.tagName).toBe(role);
	}
}

describe('token table', () => {
	beforeEach(() => {
		vi.clearAllMocks();
		tokenApi.loadApiTokens.mockResolvedValue({
			success: true,
			data: [token('a', 'Laptop'), token('b', 'Phone')]
		});
		webhookApi.listWebhookEndpoints.mockResolvedValue([]);
		serverApi.loadServerCapabilities.mockResolvedValue([]);
	});

	for (const [layout, css] of [
		['wide', ''],
		['narrow', NARROW_LAYOUT]
	] as const) {
		it(`keeps its rows, headers and cells in the ${layout} layout`, async () => {
			const style = document.createElement('style');
			style.textContent = css;
			document.head.append(style);
			const table = await tokenTable();

			expectExplicitRoles(table);
			const headers = within(table).getAllByRole('columnheader');
			expect(headers.map((header) => header.textContent?.trim())).toEqual([
				'Name',
				'Permissions',
				'Last used',
				'Created / Expires',
				'Actions'
			]);
			const rows = within(table).getAllByRole('row');
			expect(rows).toHaveLength(3);
			const cells = within(rows[1]!).getAllByRole('cell');
			expect(cells).toHaveLength(5);
			expect(within(cells[4]!).getByRole('button', { name: 'Revoke' })).toBeTruthy();
			style.remove();
		});
	}
});
