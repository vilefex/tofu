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

    static func present(
        from controller: UIViewController, url: String, title: String, subtitles: [JSON] = [], source: UIView? = nil
    ) {
        let language = Locale.current.languageCode ?? "en"
        let subtitle = (subtitles.first { $0.str("lang").hasPrefix(language) } ?? subtitles.first)?.str("url")
        var options: [(String, () -> Void)] = []
        for player in all {
            guard let link = URL(string: player.link(url, subtitle, title)), UIApplication.shared.canOpenURL(link) else {
                continue
            }
            options.append((player.name, {
                keepServing()
                UIApplication.shared.open(link)
            }))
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
