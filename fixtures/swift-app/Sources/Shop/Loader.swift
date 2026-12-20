import Foundation
import Alamofire

public struct Loader {
    public init() {}

    public func fetch(_ url: URL) async throws -> Data {
        let (data, _) = try await URLSession.shared.data(from: url)
        return data
    }

    public func config(_ path: String) -> Data {
        let raw = FileManager.default.contents(atPath: path)
        return raw!
    }

    public func cached() -> Cart {
        return try! Cart().loaded()
    }
}

extension Cart {
    func loaded() throws -> Cart {
        try load([[1]])
        return self
    }
}
