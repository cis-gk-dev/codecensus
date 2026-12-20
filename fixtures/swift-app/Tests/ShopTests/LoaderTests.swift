import Testing
@testable import Shop

@Test func loaderBuildsACart() {
    #expect(Loader().cached().total == 1)
}
