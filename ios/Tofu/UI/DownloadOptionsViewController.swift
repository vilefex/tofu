import UIKit

/// Pick the video quality, audio tracks, subtitles and extras to save.
final class DownloadOptionsViewController: UITableViewController {
    private let videos: [JSON]
    private let audios: [JSON]
    private let subtitles: [JSON]
    private let done: (JSON) -> Void

    private var video: Int?
    private var audio = Set<Int>()
    private var subs = Set<Int>()
    private var extras = Set<Int>()
    private let extraNames = [
        t("Объединить видео и звук (MP4)", "Merge video and audio (MP4)"),
        t("Субтитры в VTT вместо SRT", "Subtitles as VTT instead of SRT"),
        t("Обложка", "Cover image"),
        t("Описание", "Description"),
    ]

    init(streams: [JSON], subtitles: [JSON], done: @escaping (JSON) -> Void) {
        videos = streams.filter { $0.bool("has_video") }
        audios = streams.filter { !$0.bool("has_video") }
        self.subtitles = subtitles
        self.done = done
        super.init(style: .insetGrouped)
        let index = { (list: [JSON], pick: JSON?) -> Int? in
            guard let key = pick?.str("key") else { return nil }
            return list.firstIndex { $0.str("key") == key }
        }
        video = index(videos, Settings.pickVideo(streams, limit: Settings.downloadQuality))
        if let preferred = index(audios, Settings.pickAudio(streams)) { audio.insert(preferred) }
        if Settings.subtitles, let pick = Settings.pickSubtitle(subtitles),
           let found = subtitles.firstIndex(where: { $0.str("lang") == pick.str("lang") && $0.bool("auto") == pick.bool("auto") }) {
            subs.insert(found)
        }
        extras = []
        for (position, enabled) in [Settings.merge, Settings.vtt, Settings.cover, Settings.description].enumerated() where enabled {
            extras.insert(position)
        }
        title = t("Скачать", "Download")
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidLoad() {
        super.viewDidLoad()
        navigationItem.leftBarButtonItem = UIBarButtonItem(
            barButtonSystemItem: .cancel, target: self, action: #selector(cancel))
        navigationItem.rightBarButtonItem = UIBarButtonItem(
            title: t("Скачать", "Download"), style: .done, target: self, action: #selector(confirm))
    }

    override func numberOfSections(in tableView: UITableView) -> Int { 4 }

    override func tableView(_ tableView: UITableView, titleForHeaderInSection section: Int) -> String? {
        [t("Видео (нажмите ещё раз, чтобы не скачивать)", "Video (tap again to skip)"),
         t("Аудиодорожки", "Audio tracks"), t("Субтитры", "Subtitles"), t("Дополнительно", "Extras")][section]
    }

    override func tableView(_ tableView: UITableView, numberOfRowsInSection section: Int) -> Int {
        [videos.count, audios.count, subtitles.count, extraNames.count][section]
    }

    override func tableView(_ tableView: UITableView, cellForRowAt path: IndexPath) -> UITableViewCell {
        let cell = UITableViewCell()
        cell.textLabel?.numberOfLines = 0
        let checked: Bool
        switch path.section {
        case 0:
            cell.textLabel?.text = describe(videos[path.row])
            checked = video == path.row
        case 1:
            cell.textLabel?.text = describe(audios[path.row])
            checked = audio.contains(path.row)
        case 2:
            cell.textLabel?.text = subtitles[path.row].str("name")
            checked = subs.contains(path.row)
        default:
            cell.textLabel?.text = extraNames[path.row]
            checked = extras.contains(path.row)
        }
        cell.accessoryType = checked ? .checkmark : .none
        return cell
    }

    override func tableView(_ tableView: UITableView, didSelectRowAt path: IndexPath) {
        switch path.section {
        case 0: video = video == path.row ? nil : path.row
        case 1: audio.formSymmetricDifference([path.row])
        case 2: subs.formSymmetricDifference([path.row])
        default: extras.formSymmetricDifference([path.row])
        }
        tableView.reloadSections([path.section], with: .none)
    }

    @objc private func cancel() {
        dismiss(animated: true)
    }

    @objc private func confirm() {
        var args: JSON = [
            "audio_keys": audio.sorted().map { audios[$0].str("key") },
            "subtitles": subs.sorted().map { ["lang": subtitles[$0].str("lang"), "auto": subtitles[$0].bool("auto")] },
            "merge": extras.contains(0),
            "sub_format": extras.contains(1) ? "vtt" : "srt",
            "thumbnail": extras.contains(2),
            "description": extras.contains(3),
        ]
        if let video = video { args["video_key"] = videos[video].str("key") }
        dismiss(animated: true) { [done] in done(args) }
    }
}
