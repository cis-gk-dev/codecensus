import XCTest
@testable import Shop

final class CartTests: XCTestCase {
    func testAddRejectsNonPositive() {
        let cart = Cart()
        XCTAssertThrowsError(try cart.add(0))
    }

    func testTotalSumsLines() throws {
        let cart = Cart()
        try cart.add(5)
        XCTAssertEqual(cart.total, 5)
    }
}
