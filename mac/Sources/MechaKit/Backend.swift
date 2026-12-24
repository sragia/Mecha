import Foundation

/// Finds the two things the backend needs. An app opened from the Finder has almost no PATH, so
/// Node.js is looked for where the usual installers put it, and at last by asking the login shell.
public enum BackendFinder {
    public nonisolated static let minimumNode = 22
    public static let nodeKey = "NodePath"

    public enum Failure: LocalizedError {
        case noBackend, noNode(found: String?)
        public var errorDescription: String? {
            switch self {
            case .noBackend: "Mecha’s folder was moved or deleted."
            case .noNode: "Node.js \(minimumNode) or newer was not found."
            }
        }
        public var recoverySuggestion: String? {
            switch self {
            case .noBackend: "Build the app again with mac/build.sh in the Mecha folder."
            case .noNode(let found):
                (found.map { "Found only \($0). " } ?? "") + "Install it from nodejs.org, or choose the node program yourself."
            }
        }
    }

    /// The Mecha folder: around the app, else where the app was built.
    public static func root(bundle: Bundle = .main) throws -> URL {
        let around = bundle.bundleURL.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let built = (bundle.object(forInfoDictionaryKey: "MechaRoot") as? String).map { URL(filePath: $0) }
        for candidate in [around, built].compactMap({ $0 })
        where FileManager.default.fileExists(atPath: candidate.appending(path: "cli/mecha.mjs").path) {
            return candidate
        }
        throw Failure.noBackend
    }

    public static func candidates(home: URL, environment: [String: String], chosen: String?, built: String?) -> [URL] {
        let files = FileManager.default
        var paths = [environment["MECHA_NODE"], chosen, built].compactMap { $0 }
        paths += (environment["PATH"] ?? "").split(separator: ":").map { "\($0)/node" }
        paths += ["/opt/homebrew/bin/node", "/usr/local/bin/node", "/opt/local/bin/node"]
        // Version managers keep one folder per version; the newest first.
        for (folder, tail) in [(".nvm/versions/node", "bin/node"), (".local/share/fnm/node-versions", "installation/bin/node"),
                               ("Library/Application Support/fnm/node-versions", "installation/bin/node"),
                               (".local/share/mise/installs/node", "bin/node"), (".asdf/installs/nodejs", "bin/node")] {
            let versions = (try? files.contentsOfDirectory(atPath: home.appending(path: folder).path)) ?? []
            paths += versions.sorted { $0.compare($1, options: .numeric) == .orderedDescending }.map { home.appending(path: "\(folder)/\($0)/\(tail)").path }
        }
        paths += [".volta/bin/node", ".local/bin/node"].map { home.appending(path: $0).path }
        var seen = Set<String>()
        return paths.filter { seen.insert($0).inserted && files.isExecutableFile(atPath: $0) }.map { URL(filePath: $0) }
    }

    public static func node(bundle: Bundle = .main, defaults: UserDefaults = .standard) async throws -> URL {
        let found = candidates(
            home: FileManager.default.homeDirectoryForCurrentUser, environment: ProcessInfo.processInfo.environment,
            chosen: defaults.string(forKey: nodeKey), built: bundle.object(forInfoDictionaryKey: "MechaNode") as? String
        )
        var tooOld: String?
        for candidate in found {
            guard let version = await run(candidate, ["--version"]) else { continue }
            if (majorVersion(version) ?? 0) >= minimumNode { return candidate }
            tooOld = tooOld ?? "\(version) at \(candidate.path)"
        }
        let shell = URL(filePath: ProcessInfo.processInfo.environment["SHELL"] ?? "/bin/zsh")
        // Startup files may print things of their own; the path is the last line.
        if let answer = await run(shell, ["-lic", "command -v node"])?.split(separator: "\n").last.map(String.init),
           FileManager.default.isExecutableFile(atPath: answer), let version = await run(URL(filePath: answer), ["--version"]),
           (majorVersion(version) ?? 0) >= minimumNode {
            return URL(filePath: answer)
        }
        throw Failure.noNode(found: tooOld)
    }

    public static func majorVersion(_ text: String) -> Int? {
        guard text.hasPrefix("v") else { return nil }
        return Int(text.dropFirst().prefix { $0.isNumber })
    }

    /// The output of a short command, or nil when it fails or takes longer than five seconds.
    private static func run(_ program: URL, _ arguments: [String]) async -> String? {
        let process = Process()
        process.executableURL = program
        process.arguments = arguments
        let pipe = Pipe()
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        process.standardInput = FileHandle.nullDevice
        let ended = AsyncStream<Void> { continuation in process.terminationHandler = { _ in continuation.finish() } }
        guard (try? process.run()) != nil else { return nil }
        let timer = Task {
            try await Task.sleep(for: .seconds(5))
            process.terminate()
        }
        for await _ in ended {}
        timer.cancel()
        guard process.terminationStatus == 0 else { return nil }
        let text = String(decoding: pipe.fileHandleForReading.availableData, as: UTF8.self)
        return text.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
