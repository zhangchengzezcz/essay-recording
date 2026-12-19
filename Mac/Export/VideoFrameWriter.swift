import AVFoundation
import CoreVideo

/// Routes rendered frames to the encoder. A second timestamp extends the final still.
struct VideoFrameWriter {
    let pool: CVPixelBufferPool?
    let append: (CVPixelBuffer, CMTime, CMTime?) async throws -> Void
    let finish: () -> Void

    init(writer: AVAssetWriter, input: AVAssetWriterInput, width: Int, height: Int) throws {
        guard writer.canAdd(input) else {
            throw WritingProcessExportError.writerInitializationFailed("HEVC input is unavailable.")
        }
        let attributes: [String: Any] = [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
            kCVPixelBufferWidthKey as String: width,
            kCVPixelBufferHeightKey as String: height,
            kCVPixelBufferCGImageCompatibilityKey as String: true,
            kCVPixelBufferCGBitmapContextCompatibilityKey as String: true
        ]

        if #available(macOS 26, *) {
            let receiver = writer.inputPixelBufferReceiver(for: input, pixelBufferAttributes: nil)
            try writer.start()
            var reusablePool: CVPixelBufferPool?
            CVPixelBufferPoolCreate(nil, nil, attributes as CFDictionary, &reusablePool)
            pool = reusablePool
            append = { buffer, time, tail in
                // Rendering has finished and the buffer is unlocked. Never mutate it after this point.
                let frame = CVReadOnlyPixelBuffer(unsafeBuffer: buffer)
                try await receiver.append(frame, with: time)
                if let tail {
                    try await receiver.append(frame, with: tail)
                }
            }
            finish = { receiver.finish() }
        } else {
            // Keep compatibility with macOS 14 and 15.
            let adaptor = AVAssetWriterInputPixelBufferAdaptor(
                assetWriterInput: input, sourcePixelBufferAttributes: attributes
            )
            writer.add(input)
            guard writer.startWriting() else {
                throw WritingProcessExportError.writerInitializationFailed(
                    writer.error?.localizedDescription ?? "Unable to start video export."
                )
            }
            pool = adaptor.pixelBufferPool
            append = { buffer, time, tail in
                for timestamp in [time, tail].compactMap({ $0 }) {
                    while !input.isReadyForMoreMediaData {
                        guard writer.status == .writing else {
                            throw WritingProcessExportError.writerAppendFailed
                        }
                        try await Task.sleep(for: .milliseconds(5))
                    }
                    guard adaptor.append(buffer, withPresentationTime: timestamp) else {
                        throw WritingProcessExportError.writerAppendFailed
                    }
                }
            }
            finish = { input.markAsFinished() }
        }
    }
}
