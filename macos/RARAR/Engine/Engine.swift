import CRarar
import Foundation

/// Accès au moteur Rust par son interface C (`rarar.h`).
nonisolated enum Engine {
    static var version: String { String(cString: rarar_version()) }

    /// Les styles de l'app, dans l'ordre où les montrer.
    static let styles: [AppStyle] = (try? decode(rarar_themes())) ?? []

    /// Lit le contenu d'une archive. Peut être long : à appeler hors du thread principal.
    static func list(_ url: URL, password: String?) throws -> ArchiveListing {
        struct Reply: Decodable {
            var ok: ArchiveListing?
            var error: EngineError?
        }
        let json = rarar_list(url.path, password)
        let reply: Reply = try decode(json)
        if let listing = reply.ok { return listing }
        throw reply.error ?? .internalError
    }

    /// Lance un travail et attend sa fin. Annuler la tâche Swift annule le travail.
    static func run(_ request: JobRequest) async throws -> JobSummary {
        let job = try EngineJob(request)
        while true {
            let status = try job.poll()
            switch status.state {
            case .running, .paused:
                do { try await Task.sleep(for: .milliseconds(30)) } catch { job.cancel() }
            case .finished:
                guard let summary = status.summary else { throw EngineError.internalError }
                return summary
            case .cancelled: throw CancellationError()
            case .failed: throw status.error ?? .internalError
            }
            if Task.isCancelled { await Task.yield() }
        }
    }

    fileprivate static func decode<T: Decodable>(_ json: UnsafeMutablePointer<CChar>?) throws -> T {
        guard let json else { throw EngineError.internalError }
        defer { rarar_string_free(json) }
        return try JSONDecoder().decode(T.self, from: Data(bytes: json, count: strlen(json)))
    }
}

/// Un travail en cours dans le moteur.
nonisolated final class EngineJob: @unchecked Sendable {
    // Sûr entre threads : le moteur protège lui-même son état, et le pointeur ne change jamais.
    private let handle: OpaquePointer

    init(_ request: JobRequest) throws {
        let json = try JSONEncoder().encode(request)
        guard let handle = rarar_job_start(String(decoding: json, as: UTF8.self)) else {
            throw EngineError.internalError
        }
        self.handle = handle
    }

    func poll() throws -> JobStatus { try Engine.decode(rarar_job_poll(handle)) }
    func setPaused(_ paused: Bool) { rarar_job_set_paused(handle, paused ? 1 : 0) }
    func cancel() { rarar_job_cancel(handle) }

    deinit {
        // Attend la fin du travail et l'effacement de ses restes, donc jamais sur le thread principal.
        nonisolated(unsafe) let handle = handle
        DispatchQueue.global(qos: .utility).async { rarar_job_free(handle) }
    }
}

nonisolated extension EngineError {
    static let internalError = EngineError(code: "other", message: "internal error")

    static func wrap(_ error: any Error) -> EngineError {
        error as? EngineError ?? EngineError(code: "other", message: error.localizedDescription)
    }
}
