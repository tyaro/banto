export interface ErrorFixtureSettings {
	mode: 'client' | 'server';
	header: string;
	error: string;
	errorLabel: string;
	errorHint: string;
	lateError: string;
	lateErrorDismiss: string;
	paged: boolean;
}

declare global {
	interface Window {
		gridErrorFixture: ErrorFixtureSettings;
	}
}
