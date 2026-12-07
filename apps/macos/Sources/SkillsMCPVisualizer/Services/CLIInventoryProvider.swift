import Foundation

enum CLIInventoryScanStatus: Sendable, Equatable {
    case complete
    case partial
}

struct CLIInventoryScanResult: Sendable {
    let sharedSnapshot: SharedInventorySnapshotV3
    let snapshot: InventorySnapshot
    let status: CLIInventoryScanStatus
}

enum CLIInventoryProviderError: LocalizedError, Sendable {
    case executableNotFound(searches: [String])
    case launchFailed(String)
    case cancelled
    case failed(status: Int32, message: String)
    case invalidOutput(String)
    case unsupportedContract(schemaVersion: Int, producer: String)

    var errorDescription: String? {
        switch self {
        case let .executableNotFound(searches):
            return "The bundled Loadglass CLI was not found. Searched: \(searches.joined(separator: ", "))."
        case let .launchFailed(message):
            return "Could not start the Loadglass CLI: \(message)"
        case .cancelled:
            return "The Loadglass CLI scan was cancelled."
        case let .failed(status, message):
            return "The Loadglass CLI exited with status \(status): \(message)"
        case let .invalidOutput(message):
            return "The Loadglass CLI returned invalid inventory data: \(message)"
        case let .unsupportedContract(schemaVersion, producer):
            return "The Loadglass CLI returned schema \(schemaVersion) from \(producer); this app supports schema 3 from skills-mcp."
        }
    }
}

struct CLIInventoryProvider: Sendable {
    private let explicitExecutableURL: URL?
    private let environment: [String: String]
    private let workingDirectoryURL: URL?

    init(
        executableURL: URL? = nil,
        environment: [String: String] = ProcessInfo.processInfo.environment,
        workingDirectoryURL: URL? = nil
    ) {
        explicitExecutableURL = executableURL
        self.environment = environment
        self.workingDirectoryURL = workingDirectoryURL
    }

    func scan(
        workspaces: [Workspace],
        authorizedSkillRoots: [Workspace] = [],
        includeSystemSources: Bool = true,
        progress: (@Sendable (InventoryScanProgress) -> Void)? = nil
    ) async throws -> CLIInventoryScanResult {
        let executableURL = try resolveExecutable()
        var arguments = ["scan", "--format", "json", "--progress", "jsonl"]
        if includeSystemSources {
            arguments.append("--include-system")
        }
        for workspace in workspaces {
            arguments.append(contentsOf: ["--workspace", workspace.path])
            let clients = workspace.enabledClients
                .map(\.schemaSlug)
                .sorted()
                .joined(separator: ",")
            arguments.append(contentsOf: [
                "--workspace-client",
                "\(workspace.path)=\(clients.isEmpty ? "__none__" : clients)"
            ])
        }
        for root in authorizedSkillRoots {
            arguments.append(contentsOf: ["--skill-root", root.path])
        }

        let session = CLIProcessSession(
            executableURL: executableURL,
            arguments: arguments,
            environment: environment,
            workingDirectoryURL: workingDirectoryURL,
            progress: progress
        )
        let output: CLIProcessOutput
        do {
            output = try await withTaskCancellationHandler {
                try await Task.detached(priority: .userInitiated) {
                    try session.run()
                }.value
            } onCancel: {
                session.cancel()
            }
        } catch is CancellationError {
            session.cancel()
            throw CLIInventoryProviderError.cancelled
        }

        if Task.isCancelled {
            throw CLIInventoryProviderError.cancelled
        }
        if output.terminationStatus == 4 {
            throw CLIInventoryProviderError.cancelled
        }
        guard output.terminationStatus == 0 || output.terminationStatus == 3 else {
            throw CLIInventoryProviderError.failed(
                status: output.terminationStatus,
                message: Self.safeProcessMessage(output.stderr)
            )
        }

        let shared: SharedInventorySnapshotV3
        do {
            shared = try JSONDecoder().decode(SharedInventorySnapshotV3.self, from: output.stdout)
        } catch {
            throw CLIInventoryProviderError.invalidOutput(
                "JSON decoding failed: \(error.localizedDescription). CLI stderr: \(Self.safeProcessMessage(output.stderr))"
            )
        }
        guard shared.schemaVersion == 3, shared.producer.name == "skills-mcp" else {
            throw CLIInventoryProviderError.unsupportedContract(
                schemaVersion: shared.schemaVersion,
                producer: shared.producer.name
            )
        }

        return CLIInventoryScanResult(
            sharedSnapshot: shared,
            snapshot: SharedInventorySnapshotAdapter.inventorySnapshot(from: shared),
            status: output.terminationStatus == 3 || shared.scan.status == "partial" ? .partial : .complete
        )
    }

    private func resolveExecutable() throws -> URL {
        var searches: [URL] = []
        if let explicitExecutableURL {
            searches.append(explicitExecutableURL)
        }
        // LOADGLASS_CLI_PATH, then the pre-rename variable (ADR-020).
        for key in ["LOADGLASS_CLI_PATH", "SKILLS_MCP_VISUALIZER_CLI_PATH"] {
            if let configured = environment[key], !configured.isEmpty {
                searches.append(URL(fileURLWithPath: configured))
            }
        }
        // Each location is tried as `loadglass`, then as the pre-rename
        // `skills-mcp-visualizer` (kept for one release).
        let names = ["loadglass", "skills-mcp-visualizer"]
        if let bundleURL = Bundle.main.bundleURL as URL? {
            for name in names {
                searches.append(bundleURL.appendingPathComponent("Contents/Helpers/\(name)"))
                searches.append(bundleURL.deletingLastPathComponent().appendingPathComponent("Helpers/\(name)"))
            }
        }
        let cwd = URL(fileURLWithPath: environment["PWD"] ?? FileManager.default.currentDirectoryPath)
        for name in names {
            searches.append(cwd.appendingPathComponent(".build/arm64-apple-macosx/debug/\(name)"))
            searches.append(cwd.appendingPathComponent("target/debug/\(name)"))
            searches.append(URL(fileURLWithPath: "/opt/homebrew/bin/\(name)"))
            searches.append(URL(fileURLWithPath: "/usr/local/bin/\(name)"))
        }

        var seen = Set<String>()
        for candidate in searches where seen.insert(candidate.standardizedFileURL.path).inserted {
            if FileManager.default.isExecutableFile(atPath: candidate.path) {
                return candidate
            }
        }
        throw CLIInventoryProviderError.executableNotFound(searches: searches.map(\.path))
    }

    private static func safeProcessMessage(_ data: Data) -> String {
        let text = String(decoding: data, as: UTF8.self)
            .split(whereSeparator: \.isNewline)
            .suffix(4)
            .joined(separator: " ")
        return text.isEmpty ? "No diagnostic output was returned." : String(text.prefix(1_000))
    }
}

private struct CLIProcessOutput: Sendable {
    let stdout: Data
    let stderr: Data
    let terminationStatus: Int32
}

private final class CLIProcessSession: @unchecked Sendable {
    private let executableURL: URL
    private let arguments: [String]
    private let environment: [String: String]
    private let workingDirectoryURL: URL?
    private let progress: (@Sendable (InventoryScanProgress) -> Void)?
    private let lock = NSLock()
    private var process: Process?

    init(
        executableURL: URL,
        arguments: [String],
        environment: [String: String],
        workingDirectoryURL: URL?,
        progress: (@Sendable (InventoryScanProgress) -> Void)?
    ) {
        self.executableURL = executableURL
        self.arguments = arguments
        self.environment = environment
        self.workingDirectoryURL = workingDirectoryURL
        self.progress = progress
    }

    func run() throws -> CLIProcessOutput {
        let process = Process()
        process.executableURL = executableURL
        process.arguments = arguments
        process.environment = environment
        process.currentDirectoryURL = workingDirectoryURL

        let stdoutPipe = Pipe()
        let stderrPipe = Pipe()
        process.standardOutput = stdoutPipe
        process.standardError = stderrPipe
        lock.lock()
        self.process = process
        lock.unlock()

        let stdoutHandle = stdoutPipe.fileHandleForReading
        let stderrHandle = stderrPipe.fileHandleForReading
        let stdoutDone = DispatchSemaphore(value: 0)
        let stderrDone = DispatchSemaphore(value: 0)
        let stdoutBox = DataBox()
        let stderrBox = DataBox()

        DispatchQueue.global(qos: .userInitiated).async {
            stdoutBox.set(stdoutHandle.readDataToEndOfFile())
            stdoutDone.signal()
        }
        DispatchQueue.global(qos: .userInitiated).async {
            stderrBox.set(Self.readProgress(from: stderrHandle, progress: self.progress))
            stderrDone.signal()
        }

        do {
            try process.run()
        } catch {
            stdoutHandle.closeFile()
            stderrHandle.closeFile()
            throw CLIInventoryProviderError.launchFailed(error.localizedDescription)
        }
        process.waitUntilExit()
        stdoutDone.wait()
        stderrDone.wait()
        lock.lock()
        self.process = nil
        lock.unlock()
        return CLIProcessOutput(
            stdout: stdoutBox.value,
            stderr: stderrBox.value,
            terminationStatus: process.terminationStatus
        )
    }

    func cancel() {
        lock.lock()
        let process = self.process
        lock.unlock()
        process?.terminate()
    }

    private static func readProgress(
        from handle: FileHandle,
        progress: (@Sendable (InventoryScanProgress) -> Void)?
    ) -> Data {
        var raw = Data()
        var pending = Data()
        while true {
            let chunk = handle.availableData
            guard !chunk.isEmpty else { break }
            raw.append(chunk)
            pending.append(chunk)
            while let newline = pending.firstIndex(of: 10) {
                let line = pending.prefix(upTo: newline)
                pending.removeSubrange(...newline)
                emitProgress(line, progress: progress)
            }
        }
        if !pending.isEmpty {
            emitProgress(pending, progress: progress)
        }
        return raw
    }

    private static func emitProgress(
        _ data: Data,
        progress: (@Sendable (InventoryScanProgress) -> Void)?
    ) {
        guard let progress,
              let event = try? JSONDecoder().decode(SharedInventoryProgressEventV1.self, from: data) else { return }
        let message = event.message ?? event.path ?? event.phase
        progress(InventoryScanProgress(
            completedSources: event.completed ?? 0,
            totalSources: max((event.completed ?? 0) + 1, 1),
            currentSource: message,
            isIndeterminate: true
        ))
    }

    private final class DataBox: @unchecked Sendable {
        private let lock = NSLock()
        private var data = Data()

        var value: Data {
            lock.lock()
            defer { lock.unlock() }
            return data
        }

        func set(_ value: Data) {
            lock.lock()
            data = value
            lock.unlock()
        }
    }
}

private struct SharedInventoryProgressEventV1: Codable, Sendable {
    let phase: String
    let status: String
    let path: String?
    let message: String?
    let completed: Int?
}
