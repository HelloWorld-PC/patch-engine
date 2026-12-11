// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "HammerMenu",
    platforms: [.macOS(.v13)],
    products: [
        .executable(name: "HammerMenu", targets: ["HammerMenu"]),
    ],
    targets: [
        .executableTarget(
            name: "HammerMenu",
            path: "Sources/HammerMenu"
        ),
    ]
)
