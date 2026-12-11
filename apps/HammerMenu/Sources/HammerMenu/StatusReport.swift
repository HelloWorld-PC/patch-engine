import Foundation

struct PendingUpdate: Decodable, Identifiable, Sendable {
    let app: String
    let appId: String
    let installedVersion: String?
    let latestVersion: String?
    let deferralsLeft: Int
    let deferUntil: Int?

    var id: String { appId }
}

struct RunSummary: Decodable, Sendable {
    let at: Int
    let outcome: String
    let installed: Int
    let failed: Int
    let detail: String?
}

struct StatusReport: Decodable, Sendable {
    let engineVersion: String
    let lastRun: Int?
    let pendingUpdates: [PendingUpdate]
    let pendingCount: Int
    let deferralsLeft: Int
    let lastError: String?
    let recentRuns: [RunSummary]
}

struct HammerError: Error, Sendable {
    let message: String
}

enum ProcessRunner {
    static func run(_ executable: String, _ arguments: [String]) -> Result<Data, HammerError> {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: executable)
        process.arguments = arguments

        let stdout = Pipe()
        let stderr = Pipe()
        process.standardOutput = stdout
        process.standardError = stderr

        do {
            try process.run()
        } catch {
            return .failure(HammerError(message: "Cannot run \(executable): \(error.localizedDescription)"))
        }

        process.waitUntilExit()
        let errorData = stderr.fileHandleForReading.readDataToEndOfFile()

        if process.terminationStatus != 0 {
            let message = String(data: errorData, encoding: .utf8)?
                .trimmingCharacters(in: .whitespacesAndNewlines)
            return .failure(HammerError(message: message?.isEmpty == false ? message! : "Exit \(process.terminationStatus)"))
        }

        return .success(stdout.fileHandleForReading.readDataToEndOfFile())
    }
}
