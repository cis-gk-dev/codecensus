// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "Shop",
    platforms: [.iOS(.v15), .macOS(.v12)],
    dependencies: [
        .package(url: "https://github.com/Alamofire/Alamofire.git", from: "5.8.0"),
        .package(url: "https://github.com/pointfreeco/swift-composable-architecture", .upToNextMinor(from: "1.7.0")),
        .package(url: "https://git.internal.example/team/Billing.git", exact: "2.1.0"),
    ],
    targets: [
        .target(name: "Shop", dependencies: ["Alamofire"]),
        .executableTarget(name: "App", dependencies: ["Shop"]),
        .testTarget(name: "ShopTests", dependencies: ["Shop"]),
    ]
)
