import UIKit
import UserNotifications
import WebKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?) -> Bool {
        if PushCenter.shared.environment != nil {
            // The delegate has to be set before launch finishes; the system's own permission dialog follows.
            UNUserNotificationCenter.current().delegate = PushCenter.shared
            PushCenter.shared.connect {}
        }
        return true
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        PushCenter.shared.registered(deviceToken.map { String(format: "%02x", $0) }.joined())
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: any Error) {
        PushCenter.shared.registered(nil)
    }
}

/// Notifications from Apple's push service, only in builds signed for it (RPD_IOS_PUSH=1). The system asks the person;
/// the page registers the phone for whoever is signed in. The token stays in memory, asked afresh on every launch.
@MainActor
final class PushCenter: NSObject, UNUserNotificationCenterDelegate {
    static let shared = PushCenter()

    /// "sandbox" or "production"; nil when this build has no push.
    let environment = Bundle.main.object(forInfoDictionaryKey: "RPDPushEnvironment") as? String
    private(set) var granted = false
    private(set) var token: String?
    private var waiting: [@MainActor @Sendable () -> Void] = []
    private var tappedPage: String?
    weak var web: WebController?

    func connect(_ done: @escaping @MainActor @Sendable () -> Void) {
        // Prompts the first time only; later calls answer what the person chose.
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) { granted, _ in
            Task { @MainActor in
                let center = PushCenter.shared
                center.granted = granted
                guard granted, center.token == nil else { return done() }
                center.waiting.append(done)
                UIApplication.shared.registerForRemoteNotifications()
            }
        }
    }

    /// What the person allows now, without asking.
    func check(_ done: @escaping @MainActor @Sendable () -> Void) {
        UNUserNotificationCenter.current().getNotificationSettings { settings in
            let granted = settings.authorizationStatus == .authorized
            Task { @MainActor in
                PushCenter.shared.granted = granted
                done()
            }
        }
    }

    /// A notification the person asked for from the page, to see that notifications reach them.
    func test(title: String, body: String) {
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        content.sound = .default
        UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: "test", content: content, trigger: nil))
    }

    func registered(_ token: String?) {
        self.token = token
        let answers = waiting
        waiting = []
        answers.forEach { $0() }
    }

    func disconnect() {
        token = nil
        UIApplication.shared.unregisterForRemoteNotifications()
        UNUserNotificationCenter.current().removeAllDeliveredNotifications()
    }

    /// The page of a notification tapped before the web view existed.
    func takeTappedPage() -> String? {
        defer { tappedPage = nil }
        return tappedPage
    }

    private func open(type: String, id: Int64) {
        let known = type.range(of: "^[a-z_]{1,50}$", options: .regularExpression) != nil ? type : "none"
        let page = "/notification-log?open_type=\(known)&open_id=\(max(0, id))"
        if let web { web.open(page) } else { tappedPage = page }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, willPresent notification: UNNotification,
                                            withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void) {
        completionHandler([.banner, .list, .sound])
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
                                            withCompletionHandler completionHandler: @escaping () -> Void) {
        let info = response.notification.request.content.userInfo
        let type = info["reference_type"] as? String ?? ""
        let id = (info["reference_id"] as? NSNumber)?.int64Value ?? 0
        Task { @MainActor in PushCenter.shared.open(type: type, id: id) }
        completionHandler()
    }
}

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
        if PushCenter.shared.environment != nil {
            // The page's side of notifications, named as on Android. It lives in the page's own world; every message is
            // checked for the website's origin.
            content.add(PushHandler(self), contentWorld: .page, name: "push")
            content.addUserScript(WKUserScript(
                source: "window.NativePush = { postMessage: value => window.webkit.messageHandlers.push.postMessage(value) };",
                injectionTime: .atDocumentStart, forMainFrameOnly: true, in: .page))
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
    private final class PushHandler: NSObject, WKScriptMessageHandler {
        weak var owner: WebController?

        init(_ owner: WebController) { self.owner = owner }

        func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
            owner?.handlePush(message)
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
    /// The addresses opened in the app, not the browser (RPD_IN_APP_URLS, such as the HRMS sign-in): host and path prefix.
    private let inApp: [URL] = ((Bundle.main.object(forInfoDictionaryKey: "RPDInAppURLs") as? [String]) ?? []).compactMap(URL.init(string:))

    /// The domain the apps beside the website share with it: its host less the first label (nil under four labels, as
    /// dropping one could leave a public suffix). They open in the app without the bridges. Same rule as Android's `familyOf`.
    private lazy var family: String? = {
        let host = (origin.host ?? "").lowercased()
        return host.filter { $0 == "." }.count >= 3 ? String(host.drop { $0 != "." }.dropFirst()) : nil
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
        PushCenter.shared.web = self
        if let page = PushCenter.shared.takeTappedPage() { open(page) }
        else { webView.load(URLRequest(url: origin)) }
    }

    /// A page of the website, by its path.
    func open(_ path: String) {
        guard let url = URL(string: path, relativeTo: origin)?.absoluteURL, isFirstParty(url) else { return }
        webView.load(URLRequest(url: url))
    }

    private func handlePush(_ message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, isFirstParty(message.frameInfo.securityOrigin),
              let text = message.body as? String,
              let body = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any],
              let action = body["action"] as? String else { return }
        switch action {
        case "connect":
            guard let request = (body["request"] as? NSNumber)?.int64Value else { return }
            PushCenter.shared.connect { [weak self] in self?.answerPush(request) }
        case "disconnect":
            PushCenter.shared.disconnect()
        case "status":
            guard let request = (body["request"] as? NSNumber)?.int64Value else { return }
            PushCenter.shared.check { [weak self] in self?.answerPush(request) }
        case "settings":
            guard let url = URL(string: UIApplication.openNotificationSettingsURLString) else { return }
            UIApplication.shared.open(url, options: [:], completionHandler: nil)
        case "test":
            guard let title = body["title"] as? String, let text = body["body"] as? String else { return }
            PushCenter.shared.test(title: title, body: text)
        default:
            break
        }
    }

    private func answerPush(_ request: Int64) {
        // "tools": this app answers "status", "settings" and "test" (an older one answers none of them).
        var answer: [String: Any] = ["request": request, "permission": PushCenter.shared.granted ? "granted" : "denied", "tools": true]
        if let token = PushCenter.shared.token, let environment = PushCenter.shared.environment {
            answer["deviceToken"] = token
            answer["environment"] = environment
        }
        guard let data = try? JSONSerialization.data(withJSONObject: answer),
              let json = String(data: data, encoding: .utf8) else { return }
        webView.evaluateJavaScript("window.dispatchEvent(new CustomEvent('rpd-push',{detail:\(json)}))", completionHandler: nil)
    }

    @objc private func reload() {
        if webView.url == nil { webView.load(URLRequest(url: origin)) }
        else { webView.reload() }
    }

    private func isFirstParty(_ source: WKSecurityOrigin) -> Bool {
        source.protocol == "https" && source.host == origin.host && (source.port == 0 ? 443 : source.port) == (origin.port ?? 443)
    }

    private func isFirstParty(_ url: URL) -> Bool {
        url.scheme == "https" && url.host == origin.host && (url.port ?? 443) == (origin.port ?? 443)
    }

    /// An app beside the website: shown in the app, but the bridges answer only the website's own origin.
    private func isSibling(_ url: URL) -> Bool {
        guard let family, url.scheme == "https", (url.port ?? 443) == 443, let host = url.host else { return false }
        return host == family || host.hasSuffix("." + family)
    }

    /// An in-app address: its host, and its path or one below it. The website's bridges stay the website's.
    private func isInApp(_ url: URL) -> Bool {
        guard url.scheme == "https", url.port == nil, let host = url.host else { return false }
        return inApp.contains { entry in
            let prefix = entry.path
            return entry.host == host && (prefix.isEmpty || url.path == prefix || url.path.hasPrefix(prefix + "/"))
        }
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let url = action.request.url else { return .cancel }
        if isInApp(url) {
            if action.targetFrame == nil {
                webView.load(action.request)
                return .cancel
            }
            return .allow
        }
        let trustedBlob = url.scheme == "blob" && isFirstParty(action.sourceFrame.securityOrigin)
        if isFirstParty(url) || isSibling(url) || trustedBlob {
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
        guard message.frameInfo.isMainFrame, isFirstParty(message.frameInfo.securityOrigin),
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
