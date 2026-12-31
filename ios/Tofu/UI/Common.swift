import ImageIO
import UIKit

private let russian = ["ru", "uk", "be", "kk"].contains(Locale.preferredLanguages.first?.prefix(2).description ?? "")

/// Two languages do not justify resource plumbing.
func t(_ ru: String, _ en: String) -> String { russian ? ru : en }

func formatSize(_ bytes: Int64) -> String {
    bytes > 0 ? ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file) : ""
}

func formatDuration(_ seconds: Int64) -> String {
    guard seconds > 0 else { return "" }
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60)
    return h > 0 ? String(format: "%lld:%02lld:%02lld", h, m, s) : String(format: "%lld:%02lld", m, s)
}

/// Thumbnail loader with a bounded in-memory cache and downsampling.
enum Images {
    private static let cache: NSCache<NSString, UIImage> = {
        let cache = NSCache<NSString, UIImage>()
        cache.totalCostLimit = 24 * 1024 * 1024
        return cache
    }()

    static func load(_ url: String, width: CGFloat, done: @escaping (UIImage) -> Void) -> URLSessionDataTask? {
        if let hit = cache.object(forKey: url as NSString) {
            done(hit)
            return nil
        }
        guard let address = URL(string: url) else { return nil }
        let task = URLSession.shared.dataTask(with: address) { data, _, _ in
            guard let data = data, let image = downsample(data, width: width) else { return }
            cache.setObject(image, forKey: url as NSString, cost: Int(image.size.width * image.size.height * 4))
            DispatchQueue.main.async { done(image) }
        }
        task.resume()
        return task
    }

    private static func downsample(_ data: Data, width: CGFloat) -> UIImage? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil) else { return nil }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceThumbnailMaxPixelSize: width,
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary).map(UIImage.init(cgImage:))
    }
}

final class RemoteImageView: UIImageView {
    private var task: URLSessionDataTask?
    private var wanted = ""

    func load(_ url: String, width: CGFloat = 480) {
        task?.cancel()
        wanted = url
        image = nil
        task = Images.load(url, width: width) { [weak self] image in
            if self?.wanted == url { self?.image = image }
        }
    }
}

extension UIColor {
    static let tofuAccent = UIColor(red: 0xF7 / 255, green: 0xF3 / 255, blue: 0xE6 / 255, alpha: 1)
}

/// The standard filled or tinted iOS button with an SF Symbol.
func actionButton(_ title: String, icon: String, primary: Bool = false, action: @escaping (UIView) -> Void) -> UIButton {
    var style: UIButton.Configuration = primary ? .filled() : .gray()
    style.title = title
    style.image = UIImage(systemName: icon)
    style.imagePadding = 8
    style.cornerStyle = .large
    style.titleAlignment = .center
    style.baseForegroundColor = primary ? .black : .tofuAccent
    if primary { style.baseBackgroundColor = .tofuAccent }
    let button = UIButton(configuration: style)
    button.heightAnchor.constraint(greaterThanOrEqualToConstant: 50).isActive = true
    button.addAction(UIAction { [weak button] _ in
        if let button = button { action(button) }
    }, for: .touchUpInside)
    return button
}

extension UIViewController {
    func alert(_ message: String, title: String? = nil) {
        let alert = UIAlertController(title: title, message: message, preferredStyle: .alert)
        alert.addAction(UIAlertAction(title: "OK", style: .default))
        present(alert, animated: true)
    }

    /// Action sheet that also works on iPad.
    func choose(_ title: String, _ options: [(String, () -> Void)], from view: UIView? = nil) {
        let sheet = UIAlertController(title: title, message: nil, preferredStyle: .actionSheet)
        for (label, action) in options {
            sheet.addAction(UIAlertAction(title: label, style: .default) { _ in action() })
        }
        sheet.addAction(UIAlertAction(title: t("Отмена", "Cancel"), style: .cancel))
        anchor(sheet, view)
        present(sheet, animated: true)
    }

    func anchor(_ controller: UIViewController, _ source: UIView?) {
        let target: UIView = source ?? view
        controller.popoverPresentationController?.sourceView = target
        controller.popoverPresentationController?.sourceRect = CGRect(x: target.bounds.midX, y: target.bounds.midY, width: 1, height: 1)
    }

    func openItem(kind: String, id: String, title: String) {
        let next: UIViewController
        switch kind {
        case "channel": next = ChannelViewController(id: id, name: title)
        case "playlist": next = ListViewController(method: "playlist", args: ["id": id], title: title)
        default: next = VideoViewController(id: id)
        }
        navigationController?.pushViewController(next, animated: true)
    }
}
