import AppKit
import Foundation

@MainActor
final class StatusModel: ObservableObject {
    @Published var status: StatusReport?
    @Published var error: String?
    @Published var actionMessage: String?
    @Published var loading = false
    @Published var running = false

    init() {
        refresh()
    }

    func refresh() {
        guard !loading else { return }
        loading = true
        error = nil

        Task {
            let result = await Task.detached { Self.loadStatus() }.value

            switch result {
            case .success(let report):
                status = report
            case .failure(let failure):
                error = failure.message
            }

            loading = false
        }
    }

    func runUpdate() {
        guard !running else { return }
        running = true
        actionMessage = nil
        error = nil

        Task {
            let result = await Task.detached {
                ProcessRunner.run(Config.patchEngineBinary, ["run"])
            }.value

            switch result {
            case .success:
                actionMessage = "Update run finished."
            case .failure(let failure):
                error = failure.message
            }

            running = false
            refresh()
        }
    }

    func openHammerControl() {
        if let url = Config.hammerURL {
            NSWorkspace.shared.open(url)
        } else {
            error = "HAMMER_URL is not configured in report.env."
        }
    }

    func openLogs() {
        NSWorkspace.shared.open(Config.logsDirectory)
    }

    nonisolated private static func loadStatus() -> Result<StatusReport, HammerError> {
        let result = ProcessRunner.run(Config.patchEngineBinary, ["status", "--json"])

        switch result {
        case .failure(let failure):
            return .failure(failure)
        case .success(let data):
            do {
                let decoder = JSONDecoder()
                decoder.keyDecodingStrategy = .convertFromSnakeCase
                return .success(try decoder.decode(StatusReport.self, from: data))
            } catch {
                return .failure(HammerError(message: "Invalid status JSON: \(error.localizedDescription)"))
            }
        }
    }
}
