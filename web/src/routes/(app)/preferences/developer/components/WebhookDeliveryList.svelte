<script lang="ts">
	import type { WebhookDelivery } from '$lib/api/webhooks';
	import { formatTime, statusClassFor } from '../developer-model';
	import { number, t } from '$lib/i18n';

	interface Props {
		deliveries: WebhookDelivery[];
	}

	let { deliveries }: Props = $props();
</script>

{#if deliveries.length === 0}
	<div class="deliveries-empty">{$t('prefs_developer_no_deliveries')}</div>
{:else}
	<div class="deliveries-mini">
		{#each deliveries as delivery (delivery.id)}
			{@const latencyMs = delivery.latency_ms}
			<div class="delivery">
				<span class="ts">{formatTime(delivery.attempted_at)}</span>
				<span class="ev">{delivery.event}</span>
				<span class="target">{delivery.target}</span>
				<span class="status {statusClassFor(delivery.status_code)}">
					<span
						>{$t(
							delivery.outcome === 'delivered'
								? 'prefs_developer_delivered'
								: 'prefs_developer_failed'
						)}</span
					>
					{#if typeof delivery.status_code === 'number'}
						<span class="status-code">HTTP {delivery.status_code}</span>
					{/if}
				</span>
				<span class="latency">
					{latencyMs != null
						? $t('prefs_developer_latency_ms', {
								values: { value: $number(latencyMs) }
							})
						: '-'}
				</span>
				{#if delivery.error}
					<span class="delivery-error">{delivery.error}</span>
				{/if}
			</div>
		{/each}
	</div>
{/if}

<style>
	.deliveries-empty {
		font-size: 12px;
		color: var(--text-tertiary);
		font-style: italic;
	}

	.deliveries-mini {
		display: flex;
		flex-direction: column;
		container: delivery-list / inline-size;
	}

	.delivery {
		display: grid;
		grid-template-columns: auto minmax(0, max-content) minmax(0, 1fr) auto auto;
		gap: 10px;
		align-items: center;
		padding: 8px 0;
		border-top: 0.5px dashed var(--border-hairline);
		font-family: 'SF Mono', 'Fira Code', Menlo, ui-monospace, monospace;
		font-size: 11.5px;
	}

	.delivery:first-child {
		border-top: none;
	}

	.ts,
	.latency {
		color: var(--text-tertiary);
	}

	.ev,
	.target {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.ev {
		color: var(--text-primary);
		font-weight: 600;
	}

	.target {
		color: var(--text-secondary);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.status,
	.latency {
		text-align: right;
	}

	.status {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 1px;
	}

	.status-code {
		font-size: 10px;
		color: var(--text-tertiary);
	}

	.status.s2xx {
		color: var(--dev-term-status-2xx);
	}

	.status.s4xx {
		color: var(--dev-term-status-4xx);
	}

	.status.s5xx {
		color: var(--dev-term-status-5xx);
	}

	.delivery-error {
		grid-column: 2 / -1;
		color: var(--destructive);
		overflow-wrap: anywhere;
	}

	/* Too narrow for one line: the event and its outcome stay on the first line, the
	   target and latency move under them. */
	@container delivery-list (max-width: 479px) {
		.delivery {
			grid-template-columns: auto minmax(0, 1fr) auto;
			grid-template-areas:
				'ts ev status'
				'. target latency'
				'. error error';
			row-gap: 4px;
		}

		.ts {
			grid-area: ts;
		}

		.ev {
			grid-area: ev;
		}

		.target {
			grid-area: target;
		}

		.status {
			grid-area: status;
		}

		.latency {
			grid-area: latency;
		}

		.delivery-error {
			grid-area: error;
		}
	}
</style>
