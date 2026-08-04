import Darwin
import Foundation

@MainActor
final class InventoryFileWatcher {
    private var sources: [DispatchSourceFileSystemObject] = []
    private var descriptors: [Int32] = []
    private let onChange: @MainActor () -> Void

    init(onChange: @escaping @MainActor () -> Void) {
        self.onChange = onChange
    }

    func start(paths: [String]) {
        stop()
        let uniquePaths = Array(Set(paths)).sorted()
        for path in uniquePaths {
            let descriptor = Darwin.open(path, O_EVTONLY)
            guard descriptor >= 0 else { continue }
            let source = DispatchSource.makeFileSystemObjectSource(
                fileDescriptor: descriptor,
                eventMask: [.write, .delete, .rename, .attrib, .extend],
                queue: .main
            )
            source.setEventHandler { [weak self] in
                Task { @MainActor [weak self] in
                    self?.onChange()
                }
            }
            source.setCancelHandler {
                Darwin.close(descriptor)
            }
            descriptors.append(descriptor)
            sources.append(source)
            source.resume()
        }
    }

    func stop() {
        sources.forEach { $0.cancel() }
        sources.removeAll()
        descriptors.removeAll()
    }

    deinit {
        sources.forEach { $0.cancel() }
    }
}
