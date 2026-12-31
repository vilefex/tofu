import UIKit

struct ExternalPlayer {
    let name: String
    /// Returns the URL that makes the player open `stream`.
    let link: (_ stream: String, _ subtitle: String?, _ title: String) -> String
}

private func encode(_ value: String) -> String {
    value.addingPercentEncoding(withAllowedCharacters: CharacterSet.alphanumerics.union(CharacterSet(charactersIn: "-._~"))) ?? ""
}

enum Players {
    static let all: [ExternalPlayer] = [
        ExternalPlayer(name: "Outplayer") { url, _, title in
            "outplayer://x-callback-url/play?url=\(encode(url))&filename=\(encode(title))"
        },
        ExternalPlayer(name: "VLC") { url, sub, _ in
            "vlc-x-callback://x-callback-url/stream?url=\(encode(url))" + (sub.map { "&sub=\(encode($0))" } ?? "")
        },
        ExternalPlayer(name: "nPlayer") { url, _, _ in "nplayer-\(url)" },
        ExternalPlayer(name: "Infuse") { url, sub, title in
            "infuse://x-callback-url/play?url=\(encode(url))&filename=\(encode(title))" + (sub.map { "&sub=\(encode($0))" } ?? "")
        },
        ExternalPlayer(name: "SenPlayer") { url, sub, title in
            "senplayer://x-callback-url/play?url=\(encode(url))&name=\(encode(title))" + (sub.map { "&sub=\(encode($0))" } ?? "")
        },
        ExternalPlayer(name: "VidHub") { url, _, _ in "open-vidhub://x-callback-url/open?url=\(encode(url))" },
        ExternalPlayer(name: "Fileball") { url, _, _ in "filebox://play?url=\(encode(url))" },
        ExternalPlayer(name: "iPlay") { url, _, _ in "iplay://play/any?type=url&url=\(encode(url))" },
        ExternalPlayer(name: "SVPlayer") { url, _, _ in "svplayer://x-callback-url/stream?url=\(encode(url))" },
        ExternalPlayer(name: "Tracy") { url, _, _ in "tracy://open?url=\(encode(url))" },
    ]

    private static var task = UIBackgroundTaskIdentifier.invalid

    /// iOS suspends us once the player is in front; stay up long enough for it to read the playlists.
    private static func keepServing() {
        UIApplication.shared.endBackgroundTask(task)
        task = UIApplication.shared.beginBackgroundTask {
            UIApplication.shared.endBackgroundTask(task)
            task = .invalid
        }
    }

    /// Launches without asking iOS whether the player is installed: `canOpenURL` misses players
    /// on some devices (sideloaded builds, for one). Only the result of the launch is checked.
    private static func launch(_ player: ExternalPlayer, _ link: String, from controller: UIViewController) {
        let failed = t("Не удалось открыть \(player.name)", "Could not open \(player.name)")
        guard let address = URL(string: link) else { return controller.alert(failed) }
        keepServing()
        UIApplication.shared.open(address, options: [:]) { [weak controller] opened in
            if !opened { controller?.alert(failed) }
        }
    }

    /// Opens the default player right away; `ask` always shows the list.
    static func present(
        from controller: UIViewController, url: String, title: String, subtitles: [JSON] = [], source: UIView? = nil,
        ask: Bool = false
    ) {
        let language = Locale.current.languageCode ?? "en"
        let subtitle = (subtitles.first { $0.str("lang").hasPrefix(language) } ?? subtitles.first)?.str("url")
        if !ask, let player = all.first(where: { $0.name == Settings.player }) {
            launch(player, player.link(url, subtitle, title), from: controller)
            return
        }
        var options: [(String, () -> Void)] = all.map { player in
            (player.name, { [weak controller] in
                guard let controller = controller else { return }
                launch(player, player.link(url, subtitle, title), from: controller)
            })
        }
        options.append((t("Копировать URL", "Copy URL"), {
            keepServing()
            UIPasteboard.general.string = url
        }))
        options.append((t("Поделиться…", "Share…"), {
            guard let link = URL(string: url) else { return }
            keepServing()
            let share = UIActivityViewController(activityItems: [link], applicationActivities: nil)
            controller.anchor(share, source)
            controller.present(share, animated: true)
        }))
        controller.choose(t("Открыть в плеере", "Open with player"), options, from: source)
    }
}
