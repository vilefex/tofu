import Foundation
import Network

/// User preferences. Qualities are the short side in pixels, `auto` or `audio`.
enum Settings {
    static let auto = 0
    static let audio = -1
    static let watchQualities = [auto, 2160, 1440, 1080, 720, 480, 360, audio]
    static let downloadQualities = [2160, 1440, 1080, 720, 480, 360, audio]

    private static let store = UserDefaults.standard

    private static func value<T>(_ key: String, _ fallback: T) -> T {
        store.object(forKey: "settings." + key) as? T ?? fallback
    }

    private static func save(_ key: String, _ value: Any) {
        store.set(value, forKey: "settings." + key)
    }

    /// Name of the default player; empty asks every time.
    static var player: String {
        get { value("player", "") }
        set { save("player", newValue) }
    }
    static var watchQuality: Int {
        get { value("watchQuality", auto) }
        set { save("watchQuality", newValue) }
    }
    static var deviceAudio: Bool {
        get { value("deviceAudio", false) }
        set { save("deviceAudio", newValue) }
    }
    static var downloadQuality: Int {
        get { value("downloadQuality", 1080) }
        set { save("downloadQuality", newValue) }
    }
    static var oneTap: Bool {
        get { value("oneTap", false) }
        set { save("oneTap", newValue) }
    }
    static var merge: Bool {
        get { value("merge", true) }
        set { save("merge", newValue) }
    }
    static var subtitles: Bool {
        get { value("subtitles", false) }
        set { save("subtitles", newValue) }
    }
    static var vtt: Bool {
        get { value("vtt", false) }
        set { save("vtt", newValue) }
    }
    static var cover: Bool {
        get { value("cover", false) }
        set { save("cover", newValue) }
    }
    static var description: Bool {
        get { value("description", false) }
        set { save("description", newValue) }
    }
    static var warnCellular: Bool {
        get { value("warnCellular", true) }
        set { save("warnCellular", newValue) }
    }
    /// Off by default; turned on only after the user confirms being an adult.
    static var ageBypass: Bool {
        get { value("ageBypass", false) }
        set { save("ageBypass", newValue) }
    }
    static var searchFilter: String {
        get { value("searchFilter", "all") }
        set { save("searchFilter", newValue) }
    }
    static var suggestions: Bool {
        get { value("suggestions", true) }
        set { save("suggestions", newValue) }
    }
    /// Empty follows the system.
    static var language: String {
        get { value("language", "") }
        set { save("language", newValue) }
    }
    static var country: String {
        get { value("country", "") }
        set { save("country", newValue) }
    }

    static func reset() {
        for key in store.dictionaryRepresentation().keys where key.hasPrefix("settings.") {
            store.removeObject(forKey: key)
        }
    }

    static func applyLocale() {
        let locale = Locale.current
        Core.request("configure", [
            "language": language.isEmpty ? locale.languageCode ?? "en" : language,
            "country": country.isEmpty ? locale.regionCode ?? "US" : country,
            "age_bypass": ageBypass,
        ]) { _ in }
    }

    static func qualityName(_ quality: Int) -> String {
        switch quality {
        case auto: return t("Авто", "Auto")
        case audio: return t("Только звук", "Audio only")
        case 2160: return "4K (2160p)"
        default: return "\(quality)p"
        }
    }

    /// "1080p60" is 1080 whatever the aspect ratio.
    private static func quality(_ stream: JSON) -> Int64 {
        Int64(stream.str("label").prefix(while: \.isNumber)) ?? stream.int("height")
    }

    /// The best MP4 video not above `limit`, or the smallest one there is.
    static func pickVideo(_ streams: [JSON], limit: Int) -> JSON? {
        if limit == audio { return nil }
        let mp4 = streams.filter { $0.bool("has_video") && $0.str("container") == "mp4" }
        let adaptive = mp4.filter { !$0.bool("has_audio") }
        let videos = adaptive.isEmpty ? mp4 : adaptive
        func rank(_ stream: JSON) -> (Int64, Int, Int64, Int) {
            (quality(stream), stream.str("label").contains("HDR") ? 0 : 1, stream.int("fps"),
             stream.str("codecs").hasPrefix("avc1") ? 1 : 0)
        }
        let fitting = videos.filter { limit == auto || quality($0) <= Int64(limit) }
        return fitting.max(by: { rank($0) < rank($1) }) ?? videos.min(by: { quality($0) < quality($1) })
    }

    /// The device language if wanted and present, otherwise the original track.
    static func pickAudio(_ streams: [JSON]) -> JSON? {
        let tracks = streams.filter { !$0.bool("has_video") && $0.str("container") == "mp4" && !$0.bool("drc") }
        let device = Locale.preferredLanguages.first.map { String($0.prefix(2)) } ?? "en"
        let local = deviceAudio ? tracks.first(where: { $0.str("audio_id").hasPrefix(device) }) : nil
        return local
            ?? tracks.first(where: { $0.bool("audio_default") })
            ?? tracks.first
    }

    /// Subtitles in the device language, hand written ones first.
    static func pickSubtitle(_ subtitles: [JSON]) -> JSON? {
        let device = Locale.preferredLanguages.first.map { String($0.prefix(2)) } ?? "en"
        let matching = subtitles.filter { $0.str("lang").hasPrefix(device) }
        return matching.first(where: { !$0.bool("auto") }) ?? matching.first
    }
}

/// Tells whether the current connection is cellular or otherwise metered.
enum NetworkStatus {
    private static let monitor = NWPathMonitor()
    static var isExpensive: Bool { monitor.currentPath.isExpensive }
    static func start() {
        monitor.start(queue: DispatchQueue(label: "app.tofu.network"))
    }
}
