import Foundation
import Observation

/// Une compression, une extraction ou une vérification, avec sa progression.
@Observable
final class Operation: Identifiable {
    enum Kind { case create, extract, test }

    let id = UUID()
    let kind: Kind
    /// Nom de l'archive.
    let name: String
    private(set) var state = JobStatus.State.running
    private(set) var progress = JobProgress()
    private(set) var summary: JobSummary?
    private(set) var error: EngineError?

    @ObservationIgnored private var job: EngineJob?

    var isActive: Bool { state == .running || state == .paused }

    init(kind: Kind, name: String) {
        self.kind = kind
        self.name = name
    }

    /// Lance le travail et rend son résultat, `nil` après une annulation.
    @discardableResult
    func run(_ request: JobRequest) async throws(EngineError) -> JobSummary? {
        // Empêche la mise en veille et le ralentissement des apps en arrière-plan.
        let activity = ProcessInfo.processInfo.beginActivity(options: .userInitiated, reason: "Archive en cours")
        defer { ProcessInfo.processInfo.endActivity(activity) }
        do {
            let job = try EngineJob(request)
            self.job = job
            while true {
                let status = try job.poll()
                if progress != status.progress { progress = status.progress }
                if state != status.state { state = status.state }
                if !isActive {
                    summary = status.summary
                    error = status.error
                    break
                }
                try? await Task.sleep(for: .milliseconds(100))
            }
        } catch {
            state = .failed
            self.error = .wrap(error)
        }
        job = nil
        if state == .failed { throw error ?? .internalError }
        return summary
    }

    func togglePause() {
        guard let job, isActive else { return }
        let pause = state == .running
        job.setPaused(pause)
        state = pause ? .paused : .running
    }

    func cancel() { job?.cancel() }
}
