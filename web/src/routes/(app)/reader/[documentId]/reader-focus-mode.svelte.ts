export type FocusModeState = 'idle' | 'selecting' | 'active' | 'paused' | 'completed';

export class ReaderFocusModeController {
	state = $state<FocusModeState>('idle');
	startProgress = $state(0);
	highlightsCreated = $state(0);

	toggle(progress: number) {
		if (this.state === 'idle') {
			this.state = 'selecting';
			this.startProgress = progress;
			this.highlightsCreated = 0;
		} else if (this.state === 'active' || this.state === 'paused') {
			this.state = 'completed';
		} else {
			this.state = 'idle';
		}
	}

	recordHighlight() {
		if (this.state === 'active') this.highlightsCreated++;
	}
}
