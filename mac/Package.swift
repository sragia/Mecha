// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "Mecha",
    platforms: [.macOS(.v26)],
    targets: [
        // Everything without a view, so that it can be tested.
        .target(name: "MechaKit", swiftSettings: [.defaultIsolation(MainActor.self)]),
        .executableTarget(name: "Mecha", dependencies: ["MechaKit"], swiftSettings: [.defaultIsolation(MainActor.self)]),
        .testTarget(name: "MechaKitTests", dependencies: ["MechaKit"], swiftSettings: [.defaultIsolation(MainActor.self)]),
    ]
)
