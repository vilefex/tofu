import Foundation

typealias JSON = [String: Any]

extension Dictionary where Key == String, Value == Any {
    func str(_ key: String) -> String { self[key] as? String ?? "" }
    func int(_ key: String) -> Int64 { (self[key] as? NSNumber)?.int64Value ?? 0 }
    func bool(_ key: String) -> Bool { (self[key] as? NSNumber)?.boolValue ?? false }
    func object(_ key: String) -> JSON? { self[key] as? JSON }
    func list(_ key: String) -> [JSON] { self[key] as? [JSON] ?? [] }
}

struct CoreError: LocalizedError {
    let errorDescription: String?
}

/// Bridge to the Rust core: JSON in, JSON out.
enum Core {
    private static let queue = DispatchQueue(label: "app.tofu.core", qos: .userInitiated, attributes: .concurrent)

    static func start() {
        let support = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        _ = support.path.withCString { tofu_init($0) }
        let locale = Locale.current
        request("configure", [
            "language": locale.languageCode ?? "en",
            "country": locale.regionCode ?? "US",
        ]) { _ in }
    }

    private static func run(_ method: String, _ args: JSON) throws -> Any {
        var request = args
        request["method"] = method
        let data = try JSONSerialization.data(withJSONObject: request)
        guard let pointer = String(decoding: data, as: UTF8.self).withCString({ tofu_call($0) }) else {
            throw CoreError(errorDescription: "core")
        }
        defer { tofu_free(pointer) }
        let response = try JSONSerialization.jsonObject(with: Data(String(cString: pointer).utf8)) as? JSON ?? [:]
        if let error = response["error"] as? String { throw CoreError(errorDescription: error) }
        return response["ok"] ?? NSNull()
    }

    /// Runs off the main thread and delivers the result on it.
    static func request(_ method: String, _ args: JSON = [:], done: @escaping (Result<Any, Error>) -> Void) {
        queue.async {
            let result = Result { try run(method, args) }
            DispatchQueue.main.async { done(result) }
        }
    }
}
