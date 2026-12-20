import Foundation

public protocol Priced {
    var total: Int { get }
}

public class Cart: Priced {
    private var lines: [Int] = []

    public init() {}

    public func add(_ cents: Int) throws {
        guard cents > 0 else {
            throw CartError.invalid
        }
        lines.append(cents)
    }

    public var total: Int {
        lines.filter { $0 > 0 }.reduce(0, +)
    }

    public func load(_ rows: [[Int]]) throws {
        for row in rows {
            if let first = row.first, first > 0 && row.count > 1 {
                try add(first)
            } else {
                for extra in row {
                    if extra > 0 {
                        try add(extra)
                    }
                }
            }
        }
    }
}

public enum CartError: Error {
    case invalid
}
