<script lang="ts">
	import type { ApiTokenResponse } from '$lib/api';
	import type {
		ExpiryOption,
		PermissionKey,
		ResourceAccessLevel,
		ResourcePermissionKey
	} from '../developer-model';
	import { formatDate, formatRelative, isExpired } from '../developer-model';
	import ConfirmDialog from '$lib/components/ui/ConfirmDialog.svelte';
	import PermissionChip from './PermissionChip.svelte';
	import TokenIssueDialog from './TokenIssueDialog.svelte';
	import TokenRevealCard from './TokenRevealCard.svelte';
	import { t } from '$lib/i18n';

	interface Props {
		tokens: ApiTokenResponse[];
		loading: boolean;
		error: string | null;
		tokenCount: number;
		apiReferenceUrl: string | null;
		issueOpen: boolean;
		issueName: string;
		issuePermissions: Set<PermissionKey>;
		issueExpiry: ExpiryOption;
		creatingToken: boolean;
		issueError: string | null;
		revealToken: string | null;
		copied: boolean;
		allPermissionsSelected: boolean;
		onOpenIssue: () => void;
		onCloseIssue: () => void;
		onIssueName: (name: string) => void;
		onSetIssueResourceAccess: (resource: ResourcePermissionKey, level: ResourceAccessLevel) => void;
		onToggleIssuePermission: (permission: PermissionKey) => void;
		onToggleIssueAllPermissions: () => void;
		onIssueExpiry: (expiry: ExpiryOption) => void;
		onSubmitIssueToken: () => void;
		onCopyToken: () => void;
		onDismissToken: () => void;
		onRevokeToken: (id: string) => void;
	}

	let {
		tokens,
		loading,
		error,
		tokenCount,
		apiReferenceUrl,
		issueOpen,
		issueName,
		issuePermissions,
		issueExpiry,
		creatingToken,
		issueError,
		revealToken,
		copied,
		allPermissionsSelected,
		onOpenIssue,
		onCloseIssue,
		onIssueName,
		onSetIssueResourceAccess,
		onToggleIssuePermission,
		onToggleIssueAllPermissions,
		onIssueExpiry,
		onSubmitIssueToken,
		onCopyToken,
		onDismissToken,
		onRevokeToken
	}: Props = $props();

	let issueOpener: HTMLButtonElement | null = null;
	let issueButton = $state<HTMLButtonElement | undefined>(undefined);
	let revoking = $state<ApiTokenResponse | null>(null);

	function confirmRevoke() {
		if (!revoking) return;
		onRevokeToken(revoking.id);
		revoking = null;
	}

	function dismissToken() {
		onDismissToken();
		issueButton?.focus();
	}

	function closeIssue() {
		onCloseIssue();
		issueOpener?.focus();
		issueOpener = null;
	}
</script>

<section class="zone">
	<div class="zone-head">
		<div>
			<div class="zone-title">{$t('prefs_developer_api_tokens')}</div>
			<div class="zone-desc">{$t('prefs_developer_api_tokens_hint')}</div>
		</div>
		<div class="zone-actions">
			{#if apiReferenceUrl}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the API reference is a page the server serves, not an app route. -->
				<a class="btn ghost" href={apiReferenceUrl} target="_blank" rel="noopener"
					>{$t('prefs_developer_api_reference')}</a
				>
			{/if}
			<button
				type="button"
				class="btn primary"
				bind:this={issueButton}
				onclick={(event) => {
					issueOpener = event.currentTarget;
					onOpenIssue();
				}}>{$t('prefs_developer_issue_token')}</button
			>
		</div>
	</div>

	<div class="group">
		<div class="group-label">
			<span>{$t('prefs_developer_tokens')}</span>
			<span class="meta"
				>{$t('prefs_developer_total_count', { values: { count: tokenCount } })}</span
			>
		</div>

		<div class="group-card">
			{#if loading}
				<div class="empty">{$t('prefs_developer_loading_tokens')}</div>
			{:else if error}
				<div class="empty error" role="alert">{error}</div>
			{:else if tokens.length === 0}
				<div class="empty">
					{$t('prefs_developer_no_tokens')}
				</div>
			{:else}
				<!-- Narrow cards lay this table out as a grid, and some screen readers drop a
				     table's meaning once its display changes, so each part states its role. -->
				<!-- svelte-ignore a11y_no_redundant_roles -->
				<table class="table" role="table">
					<!-- svelte-ignore a11y_no_redundant_roles -->
					<thead role="rowgroup">
						<!-- svelte-ignore a11y_no_redundant_roles -->
						<tr role="row">
							<th role="columnheader">{$t('prefs_developer_name')}</th>
							<th role="columnheader">{$t('prefs_developer_permissions')}</th>
							<th role="columnheader">{$t('prefs_developer_last_used')}</th>
							<th role="columnheader">{$t('prefs_developer_created_expires')}</th>
							<th role="columnheader" class="col-actions">
								<span class="sr-only">{$t('common_actions')}</span>
							</th>
						</tr>
					</thead>
					<!-- svelte-ignore a11y_no_redundant_roles -->
					<tbody role="rowgroup">
						{#each tokens as token (token.id)}
							<!-- svelte-ignore a11y_no_redundant_roles -->
							<tr role="row">
								<td role="cell">
									<div class="token-name">
										<div class="token-orb" aria-hidden="true">
											<svg viewBox="0 0 24 24">
												<path d="M21 2l-9 9" />
												<path d="M15 4l5 5" />
												<circle cx="7.5" cy="16.5" r="3.5" />
											</svg>
										</div>
										<div class="token-name-text">
											<div class="name">{token.name}</div>
											<div class="prefix">{token.prefix}</div>
										</div>
									</div>
								</td>
								<td role="cell">
									<span class="permissions">
										{#each token.permissions as permission (permission)}
											<PermissionChip {permission} />
										{/each}
									</span>
								</td>
								<td role="cell" data-label={$t('prefs_developer_last_used')}>
									<span class="relative-time"
										>{formatRelative(token.last_used_at) ?? $t('prefs_developer_never')}</span
									>
								</td>
								<td role="cell" data-label={$t('prefs_developer_created_expires')}>
									<span class="relative-time">
										{formatDate(token.created_at)}
										{#if isExpired(token.expires_at)}
											<span class="small expired">
												{$t('prefs_developer_expired_on', {
													values: { date: formatDate(token.expires_at) }
												})}
											</span>
										{:else}
											<span class="small">
												{token.expires_at
													? $t('prefs_developer_expires_on', {
															values: { date: formatDate(token.expires_at) }
														})
													: $t('prefs_developer_no_expiry')}
											</span>
										{/if}
									</span>
								</td>
								<td role="cell" class="col-actions">
									<button
										type="button"
										class="btn danger compact"
										onclick={() => (revoking = token)}
									>
										{$t('prefs_developer_revoke')}
									</button>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{/if}
		</div>

		<TokenIssueDialog
			open={issueOpen}
			name={issueName}
			permissions={issuePermissions}
			expiry={issueExpiry}
			{allPermissionsSelected}
			creating={creatingToken}
			error={issueError}
			onClose={closeIssue}
			onName={onIssueName}
			onSetResourceAccess={onSetIssueResourceAccess}
			onTogglePermission={onToggleIssuePermission}
			onToggleAllPermissions={onToggleIssueAllPermissions}
			onExpiry={onIssueExpiry}
			onSubmit={onSubmitIssueToken}
		/>

		<TokenRevealCard token={revealToken} {copied} onCopy={onCopyToken} onDismiss={dismissToken} />

		{#if revoking}
			<ConfirmDialog
				open
				title={$t('prefs_developer_revoke_title', { values: { name: revoking.name } })}
				message={$t('prefs_developer_revoke_body')}
				confirmLabel={$t('prefs_developer_revoke')}
				cancelLabel={$t('common_cancel')}
				variant="destructive"
				onCancel={() => (revoking = null)}
				onConfirm={confirmRevoke}
			/>
		{/if}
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
		letter-spacing: -0.02em;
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

	.group {
		margin-bottom: 24px;
	}

	.group-label {
		font-size: 11px;
		font-weight: 600;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-tertiary);
		padding: 0 4px 8px;
		display: flex;
		justify-content: space-between;
		align-items: baseline;
	}

	.meta {
		font-size: 11px;
		font-weight: 400;
		color: var(--text-tertiary);
		text-transform: none;
		letter-spacing: -0.005em;
	}

	.group-card {
		background: var(--dev-card-bg);
		border-radius: 14px;
		overflow: hidden;
		box-shadow: inset 0 0 0 0.5px var(--border-primary);
		container-type: inline-size;
		container-name: settings-card;
	}

	.empty {
		padding: 28px 22px;
		font-size: 13px;
		color: var(--text-secondary);
		text-align: center;
	}

	.empty.error {
		color: var(--destructive);
	}

	.table {
		width: 100%;
		min-width: 620px;
		border-collapse: collapse;
		background: var(--dev-card-strong);
	}

	th {
		font-size: 10.5px;
		font-weight: 600;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-tertiary);
		text-align: left;
		padding: 12px 18px;
		border-bottom: 0.5px solid var(--border-hairline);
		background: var(--bg-secondary);
	}

	td {
		padding: 14px 18px;
		border-bottom: 0.5px solid var(--border-hairline);
		font-size: 13px;
		color: var(--text-primary);
		letter-spacing: -0.005em;
		vertical-align: middle;
	}

	tr:last-child td {
		border-bottom: none;
	}

	.col-actions {
		text-align: right;
		width: 100px;
	}

	.token-name {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
	}

	.token-orb {
		width: 28px;
		height: 28px;
		border-radius: 50%;
		flex-shrink: 0;
		background: linear-gradient(135deg, var(--dev-accent), var(--dev-scope-ext-fg));
		box-shadow:
			0 2px 8px var(--dev-accent-glow),
			inset 0 0 0 1px rgba(255, 255, 255, 0.18);
		display: flex;
		align-items: center;
		justify-content: center;
		color: var(--text-on-color);
	}

	.token-orb svg {
		width: 13px;
		height: 13px;
		stroke: currentColor;
		fill: none;
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.token-name-text {
		min-width: 0;
	}

	.name {
		font-size: 13px;
		font-weight: 500;
		color: var(--text-primary);
		letter-spacing: -0.01em;
	}

	.prefix {
		font-family: 'SF Mono', 'Fira Code', Menlo, ui-monospace, monospace;
		font-size: 11px;
		color: var(--text-tertiary);
		letter-spacing: 0.02em;
		margin-top: 1px;
	}

	.permissions {
		display: inline-flex;
		flex-wrap: wrap;
		gap: 4px;
	}

	.relative-time {
		font-size: 12.5px;
		color: var(--text-secondary);
		letter-spacing: -0.01em;
	}

	.small {
		display: block;
		font-size: 11px;
		color: var(--text-tertiary);
		margin-top: 1px;
	}

	.small.expired {
		color: var(--destructive);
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
		text-decoration: none;
		box-shadow: inset 0 0 0 0.5px var(--border-primary);
	}

	.btn.danger {
		background: transparent;
		color: var(--destructive);
		box-shadow: inset 0 0 0 0.5px var(--dev-destructive-border);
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

	/* Five columns stop fitting here, and a table that pans hides Revoke off to the
	   side. Each token becomes a card instead, with Revoke beside its name. */
	@container settings-card (max-width: 639px) {
		.table,
		tbody {
			display: block;
			min-width: 0;
		}

		thead {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
		}

		tbody tr {
			display: grid;
			grid-template-columns: minmax(0, 1fr) auto;
			grid-template-areas:
				'name actions'
				'permissions permissions'
				'used created';
			gap: 10px 14px;
			padding: 14px;
			border-bottom: 0.5px solid var(--border-hairline);
		}

		tbody tr:last-child {
			border-bottom: none;
		}

		td {
			display: block;
			padding: 0;
			border: none;
		}

		td:nth-child(1) {
			grid-area: name;
		}

		td:nth-child(2) {
			grid-area: permissions;
		}

		td:nth-child(3) {
			grid-area: used;
		}

		td:nth-child(4) {
			grid-area: created;
		}

		td.col-actions {
			grid-area: actions;
			width: auto;
		}

		/* The column headers stay in the table for screen readers; the visible label
		   is decoration, so it carries empty alternative text. */
		td[data-label]::before {
			content: attr(data-label) / '';
			display: block;
			margin-bottom: 2px;
			font-size: 10.5px;
			font-weight: 600;
			letter-spacing: 0.08em;
			text-transform: uppercase;
			color: var(--text-tertiary);
		}
	}
</style>
