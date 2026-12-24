import Foundation

/// A pair of streams that carries one JSON object per line.
public final class Connection {
    public let lines: AsyncStream<Data>
    private let output: FileHandle
    /// Set when this app started the backend.
    public let process: Process?

    public init(input: FileHandle, output: FileHandle, process: Process? = nil) {
        self.output = output
        self.process = process
        let splitter = LineSplitter()
        lines = AsyncStream { continuation in
            input.readabilityHandler = { handle in
                let chunk = handle.availableData
                guard !chunk.isEmpty else {
                    handle.readabilityHandler = nil
                    continuation.finish()
                    return
                }
                for line in splitter.add(chunk) { continuation.yield(line) }
            }
        }
    }

    public func send(_ data: Data) throws {
        try output.write(contentsOf: data + Data([0x0A]))
    }

    public func close() {
        try? output.close()
    }

    /// The app was started by `mecha dev`, which is on the other end of stdin and stdout.
    public static func attached() -> Connection {
        Connection(input: .standardInput, output: .standardOutput)
    }

    /// Starts `node cli/mecha.mjs control`.
    public static func launch(node: URL, root: URL) throws -> Connection {
        let process = Process()
        process.executableURL = node
        process.arguments = [root.appending(path: "cli/mecha.mjs").path, "control"]
        process.currentDirectoryURL = FileManager.default.homeDirectoryForCurrentUser
        let input = Pipe(), output = Pipe()
        process.standardInput = input
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        try process.run()
        return Connection(input: output.fileHandleForReading, output: input.fileHandleForWriting, process: process)
    }
}

/// Collects chunks into whole lines. Used from the one queue that reads a file handle.
public nonisolated final class LineSplitter: @unchecked Sendable {
    private var rest = Data()

    public init() {}

    public func add(_ chunk: Data) -> [Data] {
        rest.append(chunk)
        var lines: [Data] = []
        while let end = rest.firstIndex(of: 0x0A) {
            if end > rest.startIndex { lines.append(Data(rest[rest.startIndex..<end])) }
            rest = Data(rest[rest.index(after: end)...])
        }
        return lines
    }
}
