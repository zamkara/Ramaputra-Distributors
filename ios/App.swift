import UIKit
import WebKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = WebController()
        window.makeKeyAndVisible()
        self.window = window
    }
}

final class WebController: UIViewController, WKNavigationDelegate, WKDownloadDelegate {
    private lazy var webView: WKWebView = {
        let config = WKWebViewConfiguration()
        config.defaultWebpagePreferences.preferredContentMode = .mobile
        // Isolate the color bridge from page scripts; the weak handler avoids a retain cycle.
        let content = config.userContentController
        content.add(ColorHandler(self), contentWorld: .defaultClient, name: "systemBars")
        if let scriptURL = Bundle.main.url(forResource: "system-bars", withExtension: "js"),
           let script = try? String(contentsOf: scriptURL, encoding: .utf8) {
            content.addUserScript(WKUserScript(source: script, injectionTime: .atDocumentEnd,
                                               forMainFrameOnly: true, in: .defaultClient))
        }
        return WKWebView(frame: .zero, configuration: config)
    }()

    private final class ColorHandler: NSObject, WKScriptMessageHandler {
        weak var owner: WebController?

        init(_ owner: WebController) { self.owner = owner }

        func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
            owner?.applyColors(message)
        }
    }
    private var downloads: [ObjectIdentifier: URL] = [:]
    private var lightStatus = false
    private let bottom = UIView()
    private let launchMark = UIImageView(image: UIImage(named: "LaunchMark"))
    private var pendingColors: (status: UIColor, navigation: UIColor)?
    private let origin: URL = {
        guard let value = Bundle.main.object(forInfoDictionaryKey: "RPDUpstreamURL") as? String,
              let url = URL(string: value), url.scheme == "https", url.host != nil else {
            preconditionFailure("Invalid build configuration")
        }
        return url
    }()

    override var preferredStatusBarStyle: UIStatusBarStyle {
        launchMark.superview != nil ? .default : (lightStatus ? .lightContent : .darkContent)
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        guard let launchColor = UIColor(named: "LaunchBackground") else {
            preconditionFailure("Missing launch background asset")
        }
        webView.isOpaque = false
        webView.backgroundColor = .clear
        webView.scrollView.backgroundColor = .clear
        webView.alpha = 0
        setColors(status: launchColor, navigation: launchColor)
        webView.navigationDelegate = self
        webView.allowsBackForwardNavigationGestures = true
        webView.translatesAutoresizingMaskIntoConstraints = false
        bottom.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(bottom)
        view.addSubview(webView)
        launchMark.translatesAutoresizingMaskIntoConstraints = false
        launchMark.isAccessibilityElement = false
        view.addSubview(launchMark)
        NSLayoutConstraint.activate([
            webView.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor),
            webView.bottomAnchor.constraint(equalTo: view.safeAreaLayoutGuide.bottomAnchor),
            webView.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            webView.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            bottom.topAnchor.constraint(equalTo: webView.bottomAnchor),
            bottom.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            bottom.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            bottom.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            launchMark.centerXAnchor.constraint(equalTo: view.centerXAnchor),
            launchMark.centerYAnchor.constraint(equalTo: view.safeAreaLayoutGuide.centerYAnchor)
        ])
        let refresh = UIRefreshControl()
        refresh.addTarget(self, action: #selector(reload), for: .valueChanged)
        webView.scrollView.refreshControl = refresh
        webView.load(URLRequest(url: origin))
    }

    @objc private func reload() {
        if webView.url == nil { webView.load(URLRequest(url: origin)) }
        else { webView.reload() }
    }

    private func isFirstParty(_ url: URL) -> Bool {
        url.scheme == "https" && url.host == origin.host && (url.port ?? 443) == (origin.port ?? 443)
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let url = action.request.url else { return .cancel }
        let source = action.sourceFrame.securityOrigin
        let trustedBlob = url.scheme == "blob" && source.protocol == "https"
            && source.host == origin.host && (source.port == 0 ? 443 : source.port) == (origin.port ?? 443)
        if isFirstParty(url) || trustedBlob {
            if action.shouldPerformDownload { return .download }
            if action.targetFrame == nil {
                webView.load(action.request)
                return .cancel
            }
            return .allow
        }
        if action.navigationType == .linkActivated,
           ["https", "mailto", "tel"].contains(url.scheme ?? "") {
            _ = await UIApplication.shared.open(url)
        }
        return .cancel
    }

    func webView(_ webView: WKWebView, decidePolicyFor response: WKNavigationResponse) async -> WKNavigationResponsePolicy {
        response.canShowMIMEType ? .allow : .download
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        webView.scrollView.refreshControl?.endRefreshing()
        revealContent()
    }

    private func revealContent() {
        if let colors = pendingColors {
            setColors(status: colors.status, navigation: colors.navigation)
            pendingColors = nil
        }
        webView.alpha = 1
        launchMark.removeFromSuperview()
        setNeedsStatusBarAppearanceUpdate()
    }

    private func applyColors(_ message: WKScriptMessage) {
        let source = message.frameInfo.securityOrigin
        guard message.frameInfo.isMainFrame, source.protocol == "https", source.host == origin.host,
              (source.port == 0 ? 443 : source.port) == (origin.port ?? 443),
              let colors = message.body as? [String: String],
              let top = color(colors["status"]), let bottom = color(colors["navigation"]) else { return }
        if launchMark.superview != nil {
            pendingColors = (top, bottom)
        } else {
            setColors(status: top, navigation: bottom)
        }
    }

    private func setColors(status: UIColor, navigation: UIColor) {
        view.backgroundColor = status
        bottom.backgroundColor = navigation
        webView.underPageBackgroundColor = status
        var red: CGFloat = 0, green: CGFloat = 0, blue: CGFloat = 0, alpha: CGFloat = 0
        status.getRed(&red, green: &green, blue: &blue, alpha: &alpha)
        let lightStatus = red * 0.2126 + green * 0.7152 + blue * 0.0722 < 0.5
        if self.lightStatus != lightStatus {
            self.lightStatus = lightStatus
            setNeedsStatusBarAppearanceUpdate()
        }
    }

    private func color(_ value: String?) -> UIColor? {
        guard let value, value.count == 7, value.first == "#",
              let hex = UInt32(value.dropFirst(), radix: 16) else { return nil }
        return UIColor(red: CGFloat((hex >> 16) & 255) / 255,
                       green: CGFloat((hex >> 8) & 255) / 255,
                       blue: CGFloat(hex & 255) / 255, alpha: 1)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { showError(error) }
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { showError(error) }
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) { webView.reload() }

    private func showError(_ error: Error) {
        webView.scrollView.refreshControl?.endRefreshing()
        guard (error as NSError).code != NSURLErrorCancelled, presentedViewController == nil else { return }
        revealContent()
        let alert = UIAlertController(title: String(localized: "Unable to load content"),
                                      message: error.localizedDescription, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: String(localized: "Retry"), style: .default) { [weak self] _ in self?.reload() })
        present(alert, animated: true)
    }

    func webView(_ webView: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) { download.delegate = self }
    func webView(_ webView: WKWebView, navigationResponse: WKNavigationResponse, didBecome download: WKDownload) { download.delegate = self }

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse, suggestedFilename: String) async -> URL? {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        do {
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let url = folder.appendingPathComponent((suggestedFilename as NSString).lastPathComponent)
            downloads[ObjectIdentifier(download)] = url
            return url
        } catch { showError(error); return nil }
    }

    func downloadDidFinish(_ download: WKDownload) {
        guard let url = downloads.removeValue(forKey: ObjectIdentifier(download)) else { return }
        let share = UIActivityViewController(activityItems: [url], applicationActivities: nil)
        share.popoverPresentationController?.sourceView = view
        share.popoverPresentationController?.sourceRect = CGRect(x: view.bounds.midX, y: view.bounds.midY, width: 1, height: 1)
        share.completionWithItemsHandler = { _, _, _, _ in try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
        present(share, animated: true)
    }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        if let url = downloads.removeValue(forKey: ObjectIdentifier(download)) {
            try? FileManager.default.removeItem(at: url.deletingLastPathComponent())
        }
        showError(error)
    }
}
