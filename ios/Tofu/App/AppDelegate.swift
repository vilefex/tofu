import UIKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        Core.start()
        return true
    }
}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private let root = RootTabBarController()

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = root
        window.tintColor = .tofuAccent
        // The cream accent is unreadable on white, so the app stays dark like the Android one.
        window.overrideUserInterfaceStyle = .dark
        window.makeKeyAndVisible()
        self.window = window
        open(options.urlContexts)
    }

    func scene(_ scene: UIScene, openURLContexts contexts: Set<UIOpenURLContext>) {
        open(contexts)
    }

    private var background = UIBackgroundTaskIdentifier.invalid

    /// Give running downloads the grace period iOS allows.
    func sceneDidEnterBackground(_ scene: UIScene) {
        background = UIApplication.shared.beginBackgroundTask { [weak self] in self?.endBackground() }
    }

    /// Transfers cut off by suspension resume from the chunks already on disk.
    func sceneWillEnterForeground(_ scene: UIScene) {
        endBackground()
        Core.request("downloads") { result in
            let records = (try? result.get() as? [JSON]) ?? []
            for record in records where record.str("state") == "failed" && record.str("error").hasPrefix("network") {
                Core.request("retry", ["download_id": record.str("id")]) { _ in }
            }
        }
    }

    private func endBackground() {
        UIApplication.shared.endBackgroundTask(background)
        background = .invalid
    }

    /// `tofu://open?url=<youtube link>` — usable from Shortcuts and share sheets.
    private func open(_ contexts: Set<UIOpenURLContext>) {
        guard let url = contexts.first?.url,
              let link = URLComponents(url: url, resolvingAgainstBaseURL: false)?
                .queryItems?.first(where: { $0.name == "url" })?.value
        else { return }
        root.open(link: link)
    }
}
