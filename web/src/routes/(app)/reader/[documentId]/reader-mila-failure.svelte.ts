import * as apiSdk from '$lib/api';

import type { ReaderAiFailure } from './reader-realtime';

export type MilaRetryStatus = 'idle' | 'pending' | 'queued' | 'error';

export class ReaderMilaFailureController {
	failure = $state<ReaderAiFailure | null>(null);
	retryStatus = $state<MilaRetryStatus>('idle');

	report(failure: ReaderAiFailure) {
		this.failure = failure;
		this.retryStatus = 'idle';
	}

	resolve(action: string) {
		if (this.failure?.action === action) this.clear();
	}

	clear() {
		this.failure = null;
		this.retryStatus = 'idle';
	}

	async retry() {
		if (!this.failure || this.retryStatus === 'pending') return;
		const retried = this.failure;
		// A newer failure (or navigation) may replace the one being retried while the
		// request is in flight; its outcome must not be applied to the replacement.
		const isCurrent = () =>
			this.failure?.documentId === retried.documentId &&
			this.failure.action === retried.action &&
			this.failure.aiRunId === retried.aiRunId;
		this.retryStatus = 'pending';
		try {
			const { data, error } = await apiSdk.retryMilaDocumentAction({
				path: { document_id: retried.documentId, action: retried.action }
			});
			if (!isCurrent()) return;
			if (error || !data?.queued) throw new Error('Retry was not accepted');
			this.retryStatus = 'queued';
		} catch {
			if (isCurrent()) this.retryStatus = 'error';
		}
	}
}
