import UIKit

final class VideoViewController: UIViewController {
    private let id: String
    private let scroll = UIScrollView()
    private let stack = UIStackView()

    private var watchURL: String { "https://www.youtube.com/watch?v=\(id)" }

    init(id: String) {
        self.id = id
        super.init(nibName: nil, bundle: nil)
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        navigationItem.largeTitleDisplayMode = .never
        stack.axis = .vertical
        stack.spacing = 10
        stack.translatesAutoresizingMaskIntoConstraints = false
        scroll.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(scroll)
        scroll.addSubview(stack)
        NSLayoutConstraint.activate([
            scroll.topAnchor.constraint(equalTo: view.topAnchor),
            scroll.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            scroll.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            stack.topAnchor.constraint(equalTo: scroll.contentLayoutGuide.topAnchor, constant: 12),
            stack.bottomAnchor.constraint(equalTo: scroll.contentLayoutGuide.bottomAnchor, constant: -16),
            stack.leadingAnchor.constraint(equalTo: view.readableContentGuide.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: view.readableContentGuide.trailingAnchor),
        ])
        load(refresh: false)
    }

    private func load(refresh: Bool) {
        clear()
        let spinner = UIActivityIndicatorView(style: .large)
        spinner.startAnimating()
        stack.addArrangedSubview(spinner)
        Core.request("video", ["id": id, "refresh": refresh]) { [weak self] result in
            guard let self = self else { return }
            self.clear()
            switch result {
            case .success(let value): self.render(value as? JSON ?? [:])
            case .failure(let error):
                self.label(error.localizedDescription, .body, .secondaryLabel)
                self.button(t("Повторить", "Retry")) { [weak self] _ in self?.load(refresh: true) }
            }
        }
    }

    private func clear() {
        stack.arrangedSubviews.forEach { $0.removeFromSuperview() }
    }

    @discardableResult
    private func label(_ text: String, _ style: UIFont.TextStyle, _ color: UIColor = .label) -> UILabel {
        let label = UILabel()
        label.text = text
        label.font = .preferredFont(forTextStyle: style)
        label.textColor = color
        label.numberOfLines = 0
        stack.addArrangedSubview(label)
        return label
    }

    private func button(_ title: String, primary: Bool = false, action: @escaping (UIView) -> Void) {
        let button = UIButton(type: .system)
        button.setTitle(title, for: .normal)
        button.titleLabel?.font = .preferredFont(forTextStyle: .headline)
        button.backgroundColor = primary ? .systemOrange : .secondarySystemBackground
        if primary { button.setTitleColor(.black, for: .normal) }
        button.layer.cornerRadius = 10
        button.heightAnchor.constraint(equalToConstant: 46).isActive = true
        button.addAction(UIAction { _ in action(button) }, for: .touchUpInside)
        stack.addArrangedSubview(button)
    }

    private func render(_ video: JSON) {
        let info = video.object("info") ?? [:]
        let streams = video.list("streams")
        let subtitles = video.list("subtitles")
        let name = info.str("title")

        let cover = RemoteImageView()
        cover.contentMode = .scaleAspectFill
        cover.clipsToBounds = true
        cover.layer.cornerRadius = 12
        cover.backgroundColor = .secondarySystemBackground
        cover.heightAnchor.constraint(equalTo: cover.widthAnchor, multiplier: 9.0 / 16.0).isActive = true
        stack.addArrangedSubview(cover)
        cover.load(info.str("thumbnail"), width: 960)

        label(name, .title3)
        var views = info.str("views")
        if !views.isEmpty && views.allSatisfy(\.isNumber) { views += " " + t("просмотров", "views") }
        let published = info.str("published").components(separatedBy: "T").first ?? ""
        let duration = info.bool("is_live") ? "● LIVE" : formatDuration(info.int("duration_seconds"))
        label([duration, views, published].filter { !$0.isEmpty }.joined(separator: " • "), .footnote, .secondaryLabel)
        if !info.str("author").isEmpty {
            button(info.str("author")) { [weak self] _ in
                if !info.str("author_id").isEmpty {
                    self?.openItem(kind: "channel", id: info.str("author_id"), title: info.str("author"))
                }
            }
        }

        let error = video.str("error")
        if !error.isEmpty {
            label(t("Потоки недоступны: ", "Streams unavailable: ") + error, .callout, .systemRed)
            button(t("Повторить", "Retry")) { [weak self] _ in self?.load(refresh: true) }
            button(t("Сохранить обложку и описание", "Save cover and description")) { [weak self] _ in
                self?.startDownload(["thumbnail": true, "description": true])
            }
        } else {
            button(t("▶  Смотреть (все качества)", "▶  Watch (all qualities)"), primary: true) { [weak self] view in
                self?.export(name, ["mode": "adaptive"], view)
            }
            button(t("Выбрать качество и дорожку", "Choose quality and audio")) { [weak self] view in
                self?.chooseQuality(name, streams, video.bool("has_manifest"), view)
            }
            button(t("⬇  Скачать", "⬇  Download"), primary: true) { [weak self] _ in
                let options = DownloadOptionsViewController(streams: streams, subtitles: subtitles) { args in
                    self?.startDownload(args)
                }
                self?.present(UINavigationController(rootViewController: options), animated: true)
            }
            button(t("Ссылки на потоки", "Stream links")) { [weak self] view in
                self?.choose(t("Отдельный поток", "Single stream"), streams.map { stream in
                    (describe(stream), {
                        let key = stream.bool("has_video") ? "video_key" : "audio_key"
                        self?.export(name, ["mode": "direct", key: stream.str("key")], view)
                    })
                }, from: view)
            }
        }
        button(t("Копировать ссылку на видео", "Copy video link")) { [weak self] _ in
            UIPasteboard.general.string = self?.watchURL
        }

        let description = UITextView()
        description.text = info.str("description")
        description.font = .preferredFont(forTextStyle: .body)
        description.isEditable = false
        description.isScrollEnabled = false
        description.dataDetectorTypes = .link
        stack.addArrangedSubview(description)
    }

    /// Audio language is only asked when there is more than one.
    private func chooseAudio(_ streams: [JSON], _ source: UIView, _ chosen: @escaping (String) -> Void) {
        let tracks = streams.filter { !$0.bool("has_video") && $0.str("container") == "mp4" }
        if Set(tracks.map { $0.str("audio_id") }).count < 2 { return chosen("") }
        choose(t("Аудиодорожка", "Audio track"), tracks.map { track in
            (describe(track), { chosen(track.str("key")) })
        }, from: source)
    }

    private func chooseQuality(_ name: String, _ streams: [JSON], _ hasManifest: Bool, _ source: UIView) {
        var options: [(String, () -> Void)] = [
            (t("Авто — все качества и дорожки", "Auto — all qualities and tracks"), { [weak self] in
                self?.export(name, ["mode": "adaptive"], source)
            }),
        ]
        for stream in streams where stream.bool("has_video") && stream.str("container") == "mp4" {
            options.append((describe(stream), { [weak self] in
                if stream.bool("has_audio") {
                    self?.export(name, ["mode": "direct", "video_key": stream.str("key")], source)
                } else {
                    self?.chooseAudio(streams, source) { audio in
                        self?.export(name, ["mode": "adaptive", "video_key": stream.str("key"), "audio_key": audio], source)
                    }
                }
            }))
        }
        options.append((t("Только звук", "Audio only"), { [weak self] in
            self?.chooseAudio(streams, source) { audio in
                self?.export(name, ["mode": "adaptive", "audio_only": true, "audio_key": audio], source)
            }
        }))
        if hasManifest {
            options.append((t("HLS-манифест YouTube", "YouTube HLS manifest"), { [weak self] in
                self?.export(name, ["mode": "manifest"], source)
            }))
        }
        choose(t("Качество", "Quality"), options, from: source)
    }

    private func export(_ name: String, _ args: JSON, _ source: UIView) {
        var request = args
        request["id"] = id
        Core.request("export", request) { [weak self] result in
            guard let self = self else { return }
            switch result {
            case .success(let value):
                let export = value as? JSON ?? [:]
                Players.present(
                    from: self, url: export.str("url"), title: name, subtitles: export.list("subtitles"), source: source
                )
            case .failure(let error): self.alert(error.localizedDescription)
            }
        }
    }

    private func startDownload(_ args: JSON) {
        var request = args
        request["id"] = id
        Core.request("download", request) { [weak self] result in
            switch result {
            case .success: self?.alert(t("Добавлено в загрузки", "Added to downloads"))
            case .failure(let error): self?.alert(error.localizedDescription)
            }
        }
    }
}

func describe(_ stream: JSON) -> String {
    let kind: String
    if !stream.bool("has_video") {
        kind = [stream.str("audio_name"), stream.bool("drc") ? "DRC" : ""].filter { !$0.isEmpty }.joined(separator: " ")
    } else {
        kind = stream.bool("has_audio") ? t("со звуком", "with audio") : ""
    }
    let codec = stream.str("codecs").components(separatedBy: ".").first ?? ""
    return [stream.str("label"), stream.str("extension"), codec, kind, formatSize(stream.int("size"))]
        .filter { !$0.isEmpty }.joined(separator: " · ")
}
