import SwiftUI

struct ContentView: View {
    @ObservedObject var model: StatusModel

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            content
            Divider()
            actions
        }
        .frame(width: 340)
    }

    private var header: some View {
        HStack(spacing: 8) {
            Image(systemName: "hammer.fill")
                .foregroundStyle(.tint)
            Text("Hammer")
                .font(.headline)
            Spacer()
            if model.loading {
                ProgressView()
                    .controlSize(.small)
            }
            Button {
                model.refresh()
            } label: {
                Image(systemName: "arrow.clockwise")
            }
            .buttonStyle(.plain)
            .help("Refresh status")
            .disabled(model.loading || model.running)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 12)
    }

    @ViewBuilder
    private var content: some View {
        if let error = model.error {
            Text(error)
                .font(.caption)
                .foregroundStyle(.red)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(16)
        } else if let status = model.status {
            report(status)
        } else {
            Text(model.loading ? "Reading patch-engine…" : "No status available.")
                .font(.caption)
                .foregroundStyle(.secondary)
                .padding(16)
        }
    }

    private func report(_ status: StatusReport) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 8) {
                    metric("Pending", value: "\(status.pendingCount)")
                    metric("Deferrals", value: "\(status.deferralsLeft)")
                    metric("Last run", value: relativeTime(status.lastRun))
                }

                if status.pendingUpdates.isEmpty {
                    Label("Everything is up to date.", systemImage: "checkmark.circle")
                        .font(.callout)
                        .foregroundStyle(.secondary)
                } else {
                    Text("Pending updates")
                        .font(.subheadline.weight(.semibold))

                    VStack(alignment: .leading, spacing: 8) {
                        ForEach(status.pendingUpdates) { update in
                            VStack(alignment: .leading, spacing: 2) {
                                Text(update.app)
                                    .font(.callout.weight(.medium))
                                Text(versionLine(update))
                                    .font(.caption)
                                    .foregroundStyle(.secondary)
                                if update.deferralsLeft > 0 {
                                    Text("\(update.deferralsLeft) deferrals left")
                                        .font(.caption2)
                                        .foregroundStyle(.tertiary)
                                }
                            }
                            .frame(maxWidth: .infinity, alignment: .leading)
                        }
                    }
                }

                if let error = status.lastError, !error.isEmpty {
                    Text(error)
                        .font(.caption)
                        .foregroundStyle(.red)
                        .fixedSize(horizontal: false, vertical: true)
                }

                Text("patch-engine \(status.engineVersion)")
                    .font(.caption2)
                    .foregroundStyle(.tertiary)
            }
            .padding(16)
        }
        .frame(maxHeight: 360)
    }

    private var actions: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Button {
                    model.runUpdate()
                } label: {
                    if model.running {
                        ProgressView()
                            .controlSize(.small)
                    } else {
                        Label("Run update", systemImage: "arrow.down.circle")
                    }
                }
                .buttonStyle(.borderedProminent)
                .disabled(model.running || model.loading)

                Button {
                    model.openHammerControl()
                } label: {
                    Label("Hammer Control", systemImage: "safari")
                }
                .buttonStyle(.bordered)

                Button {
                    model.openLogs()
                } label: {
                    Label("Logs", systemImage: "doc.text")
                }
                .buttonStyle(.bordered)
            }

            if let message = model.actionMessage {
                Text(message)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(16)
    }

    private func metric(_ label: String, value: String) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(label)
                .font(.caption2)
                .foregroundStyle(.tertiary)
            Text(value)
                .font(.title3.weight(.semibold))
                .lineLimit(1)
                .minimumScaleFactor(0.7)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(10)
        .background(.quaternary.opacity(0.5), in: RoundedRectangle(cornerRadius: 10))
    }

    private func versionLine(_ update: PendingUpdate) -> String {
        let installed = update.installedVersion ?? "not installed"
        let latest = update.latestVersion ?? "unknown"
        return "\(installed) → \(latest)"
    }

    private func relativeTime(_ timestamp: Int?) -> String {
        guard let timestamp else {
            return "Never"
        }

        let date = Date(timeIntervalSince1970: TimeInterval(timestamp))
        return RelativeDateTimeFormatter().localizedString(for: date, relativeTo: Date())
    }
}
