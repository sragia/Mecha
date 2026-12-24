import Foundation
import Testing
@testable import MechaKit

private func addonFolder(_ files: [String]) throws -> URL {
    let dir = FileManager.default.temporaryDirectory.appending(path: "mecha-\(UUID().uuidString)")
    for file in files {
        let url = dir.appending(path: file)
        try FileManager.default.createDirectory(at: url.deletingLastPathComponent(), withIntermediateDirectories: true)
        try Data("#!/bin/sh\n".utf8).write(to: url)
        try FileManager.default.setAttributes([.posixPermissions: 0o755], ofItemAtPath: url.path)
    }
    return dir
}

@Test func splitsChunksIntoLines() {
    let splitter = LineSplitter()
    #expect(splitter.add(Data("{\"a\"".utf8)).isEmpty)
    #expect(splitter.add(Data(":1}\n\n{\"b\":2}\n{".utf8)) == [Data("{\"a\":1}".utf8), Data("{\"b\":2}".utf8)])
    #expect(splitter.add(Data("}\n".utf8)) == [Data("{}".utf8)])
}

@Test func looksForNodeWhereInstallersPutIt() throws {
    let home = try addonFolder([".nvm/versions/node/v9.1.0/bin/node", ".nvm/versions/node/v22.4.0/bin/node", ".volta/bin/node", "chosen/node"])
    defer { try? FileManager.default.removeItem(at: home) }
    let chosen = home.appending(path: "chosen/node").path
    let found = BackendFinder.candidates(home: home, environment: ["PATH": "/nowhere"], chosen: chosen, built: "/gone/node").map(\.path)
    let own = found.filter { $0.hasPrefix(home.path) }.map { String($0.dropFirst(home.path.count + 1)) }
    #expect(own == ["chosen/node", ".nvm/versions/node/v22.4.0/bin/node", ".nvm/versions/node/v9.1.0/bin/node", ".volta/bin/node"])
    #expect(!found.contains("/gone/node"))
    #expect(BackendFinder.majorVersion("v22.23.2") == 22)
    #expect(BackendFinder.majorVersion("zsh: not found") == nil)
}
