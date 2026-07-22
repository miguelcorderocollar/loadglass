// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "SkillsMCPVisualizer",
    platforms: [.macOS(.v14)],
    products: [
        .executable(name: "SkillsMCPVisualizer", targets: ["SkillsMCPVisualizer"])
    ],
    targets: [
        .executableTarget(
            name: "SkillsMCPVisualizer",
            path: "Sources/SkillsMCPVisualizer",
            resources: [.process("Resources")]
        ),
        .testTarget(
            name: "SkillsMCPVisualizerTests",
            dependencies: ["SkillsMCPVisualizer"],
            path: "Tests/SkillsMCPVisualizerTests"
        )
    ]
)
