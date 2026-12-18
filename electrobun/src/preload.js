// Runs in the page before its own scripts (Electrobun's `preload`): the same bridge the Android and iOS apps give the web app
// (app/utils/push.ts there): messages out through `window.NativePush`, `rpd-push` events back (index.ts sends them).
// `window.__RPD__` is set in front of this by the app: { version, agent }.
(() => {
	// The native web views take no user agent from the app, so the page is told what the Tauri app's header would say. Only the
	// script sees it: the server-rendered HTML does not (README.md). CEF builds already carry it in the header.
	if (!navigator.userAgent.includes('DistributorDesktop/')) {
		Object.defineProperty(Navigator.prototype, 'userAgent', { configurable: true, get: () => window.__RPD__.agent })
	}

	window.NativePush = {
		postMessage(raw) {
			let message
			try {
				message = JSON.parse(raw)
			} catch {
				return
			}
			// The one channel a page has with the app (Electrobun RPC is off for it); the app answers through `rpd-push`.
			window.__electrobunSendToHost?.(message)
		},
	}
})()
