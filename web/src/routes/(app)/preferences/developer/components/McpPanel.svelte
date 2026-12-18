<script lang="ts">
	import { t } from '$lib/i18n';
	import {
		MCP_SETTING,
		MCP_TOKEN_PLACEHOLDER,
		mcpSnippets,
		type McpAccess
	} from '../developer-model';

	interface Props {
		endpoint: string;
		available: boolean;
		onCreateToken: (access: McpAccess) => void;
	}

	let { endpoint, available, onCreateToken }: Props = $props();

	const snippets = $derived(mcpSnippets(endpoint));
	const rows = $derived([
		{ id: 'endpoint', label: $t('prefs_developer_mcp_endpoint'), value: endpoint },
		{ id: 'claude', label: $t('prefs_developer_mcp_claude_code'), value: snippets.claudeCode },
		{ id: 'json', label: $t('prefs_developer_mcp_other_clients'), value: snippets.json }
	]);

	let copiedRow = $state<string | null>(null);

	async function copy(id: string, value: string) {
		try {
			await navigator.clipboard.writeText(value);
			copiedRow = id;
			setTimeout(() => {
				if (copiedRow === id) copiedRow = null;
			}, 1400);
		} catch {
			// Clipboard is optional in non-browser test environments.
		}
	}
</script>

<section class="zone" aria-labelledby="mcp-title">
	<div class="zone-head">
		<div>
			<div class="zone-title" id="mcp-title">{$t('prefs_developer_mcp')}</div>
			<div class="zone-desc">{$t('prefs_developer_mcp_hint')}</div>
		</div>
		{#if available}
			<div class="zone-actions">
				<button type="button" class="btn ghost" onclick={() => onCreateToken('read')}
					>{$t('prefs_developer_mcp_read_token')}</button
				>
				<button type="button" class="btn primary" onclick={() => onCreateToken('write')}
					>{$t('prefs_developer_mcp_write_token')}</button
				>
			</div>
		{/if}
	</div>

	<div class="group">
		<div class="group-label">
			<span>{$t('prefs_developer_mcp_connection')}</span>
		</div>
		<div class="group-card">
			{#if available}
				{#each rows as row (row.id)}
					<div class="row">
						<div class="row-label">{row.label}</div>
						<pre class="row-value"><code>{row.value}</code></pre>
						<button type="button" class="btn ghost compact" onclick={() => copy(row.id, row.value)}>
							{$t(copiedRow === row.id ? 'common_copied' : 'common_copy')}
						</button>
					</div>
				{/each}
				<div class="note">
					{$t('prefs_developer_mcp_token_note', { values: { placeholder: MCP_TOKEN_PLACEHOLDER } })}
				</div>
			{:else}
				<div class="empty">
					{$t('prefs_developer_mcp_off', { values: { setting: MCP_SETTING } })}
				</div>
			{/if}
		</div>
	</div>
</section>

<style>
	.zone {
		margin-bottom: 56px;
	}

	.zone-head {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		gap: 24px;
		padding-bottom: 18px;
		margin-bottom: 18px;
		border-bottom: 0.5px solid var(--border-hairline);
	}

	.zone-title {
		font-family: 'New York', Georgia, serif;
		font-style: italic;
		font-size: 22px;
		letter-spacing: 0;
		color: var(--text-primary);
		line-height: 1.2;
		margin-bottom: 4px;
	}

	.zone-desc {
		font-size: 13px;
		color: var(--text-secondary);
		line-height: 1.45;
		max-width: 500px;
	}

	.zone-actions {
		display: inline-flex;
		gap: 8px;
		flex-shrink: 0;
	}

	.group-label {
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: uppercase;
		color: var(--text-tertiary);
		padding: 0 4px 8px;
	}

	.group-card {
		background: var(--dev-card-bg);
		border-radius: 14px;
		overflow: hidden;
		box-shadow: inset 0 0 0 0.5px var(--border-primary);
	}

	.row {
		display: grid;
		grid-template-columns: 120px minmax(0, 1fr) auto;
		align-items: start;
		gap: 14px;
		padding: 14px 18px;
		border-bottom: 0.5px solid var(--border-hairline);
	}

	.row-label {
		font-size: 12.5px;
		font-weight: 500;
		color: var(--text-primary);
		padding-top: 2px;
	}

	.row-value {
		margin: 0;
		overflow-x: auto;
		white-space: pre;
		font-family: 'SF Mono', 'Fira Code', Menlo, ui-monospace, monospace;
		font-size: 12px;
		line-height: 1.5;
		color: var(--text-secondary);
	}

	.row-value code {
		font: inherit;
	}

	.note,
	.empty {
		padding: 14px 18px;
		font-size: 12.5px;
		line-height: 1.45;
		color: var(--text-secondary);
	}

	.empty {
		padding: 28px 22px;
		font-size: 13px;
		text-align: center;
	}

	.btn {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 6px;
		padding: 7px 14px;
		border-radius: 8px;
		font-size: 12.5px;
		font-weight: 500;
		letter-spacing: 0;
		cursor: pointer;
		white-space: nowrap;
		border: none;
		background: none;
		color: inherit;
		font-family: inherit;
	}

	.btn.primary {
		background: var(--dev-accent);
		color: var(--text-on-color);
	}

	.btn.ghost {
		color: var(--text-primary);
		box-shadow: inset 0 0 0 0.5px var(--border-primary);
	}

	.btn.compact {
		padding: 5px 10px;
		font-size: 11.5px;
	}

	@container (max-width: 560px) {
		.zone-head {
			flex-direction: column;
			align-items: flex-start;
		}
	}

	@container (max-width: 720px) {
		.row {
			grid-template-columns: minmax(0, 1fr) auto;
		}

		.row-label {
			grid-column: 1 / -1;
		}
	}
</style>
