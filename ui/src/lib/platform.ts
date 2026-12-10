/** The webview rendering this UI: WebView2 on Windows, WebKitGTK on Linux. */
export const WEB_ENGINE: 'WebView2' | 'WebKitGTK' =
	typeof navigator !== 'undefined' && /\bWindows\b/.test(navigator.userAgent) ? 'WebView2' : 'WebKitGTK';
