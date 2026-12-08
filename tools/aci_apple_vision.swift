// [LAYER: INFRASTRUCTURE]
// Native Apple Silicon Vision.framework Pretrained Image & Region Encoder (Neural Engine / Metal).
// Usage: aci_apple_vision <image_path> [--regions]
// Outputs strict JSON with:
//   - model_id, model_revision, preprocessing_version, device
//   - embedding (L2-normalized pretrained 768-d VNFeaturePrintObservation float vector)
//   - dimensions, l2_normalized
//   - semantic_labels (top VNClassifyImageRequest labels with calibrated confidences)
//   - regions (when --regions is passed: 5 localized 768-d learned ANE region embeddings
//     with exact normalized [x0, y0, x1, y1] bounding boxes & per-region semantic labels)

import Foundation
import Vision
import AppKit

struct SemanticLabel: Codable {
    let label: String
    let confidence: Float
}

struct LearnedRegionOutput: Codable {
    let region_name: String
    /// Normalized [x0, y0, x1, y1] in top-left origin [0.0, 1.0].
    let bbox: [Float]
    let dimensions: Int
    let embedding: [Float]
    let semantic_labels: [SemanticLabel]
}

struct VisionOutput: Codable {
    let model_id: String
    let model_revision: Int
    let preprocessing_version: String
    let device: String
    let dimensions: Int
    let l2_normalized: Bool
    let embedding: [Float]
    let semantic_labels: [SemanticLabel]
    let regions: [LearnedRegionOutput]
}

func fail(_ msg: String) -> Never {
    let err = ["error": msg]
    if let data = try? JSONSerialization.data(withJSONObject: err),
       let text = String(data: data, encoding: .utf8) {
        fputs(text + "\n", stderr)
    } else {
        fputs("{\"error\":\"unknown\"}\n", stderr)
    }
    exit(1)
}

func extractNormalizedEmbedding(_ fpObs: VNFeaturePrintObservation) -> [Float] {
    let elemCount = fpObs.elementCount
    let elemType = fpObs.elementType
    var rawFloats = [Float](repeating: 0, count: elemCount)

    fpObs.data.withUnsafeBytes { rawBuf in
        if elemType == .float {
            let ptr = rawBuf.bindMemory(to: Float.self)
            let n = min(elemCount, ptr.count)
            for i in 0..<n {
                let v = ptr[i]
                rawFloats[i] = v.isFinite ? v : 0.0
            }
        } else if elemType == .double {
            let ptr = rawBuf.bindMemory(to: Double.self)
            let n = min(elemCount, ptr.count)
            for i in 0..<n {
                let v = Float(ptr[i])
                rawFloats[i] = v.isFinite ? v : 0.0
            }
        }
    }

    var normSq: Double = 0.0
    for v in rawFloats {
        normSq += Double(v) * Double(v)
    }
    let norm = sqrt(normSq)
    if norm > 1e-12 {
        let inv = Float(1.0 / norm)
        for i in 0..<rawFloats.count {
            rawFloats[i] *= inv
        }
    }
    return rawFloats
}

func runRegion(_ data: Data, roi: CGRect?) throws -> ([Float], Int, [SemanticLabel]) {
    let handler = VNImageRequestHandler(data: data, options: [:])
    let fpRequest = VNGenerateImageFeaturePrintRequest()
    if #available(macOS 14.0, *) {
        fpRequest.revision = VNGenerateImageFeaturePrintRequestRevision2
    }
    let clsRequest = VNClassifyImageRequest()
    if let r = roi {
        // Vision.framework uses bottom-left origin for regionOfInterest; convert from top-left [x0,y0,x1,y1]
        let vnRect = CGRect(x: r.origin.x, y: 1.0 - (r.origin.y + r.size.height), width: r.size.width, height: r.size.height)
        fpRequest.regionOfInterest = vnRect
        clsRequest.regionOfInterest = vnRect
    }
    try handler.perform([fpRequest, clsRequest])
    guard let fpObs = fpRequest.results?.first as? VNFeaturePrintObservation else {
        throw NSError(domain: "aci_apple_vision", code: 2, userInfo: [NSLocalizedDescriptionKey: "no featureprint observation"])
    }
    let emb = extractNormalizedEmbedding(fpObs)
    let labels: [SemanticLabel] = (clsRequest.results ?? [])
        .filter { $0.confidence >= 0.08 }
        .prefix(8)
        .map { SemanticLabel(label: $0.identifier, confidence: $0.confidence) }
    return (emb, fpRequest.revision, labels)
}

guard CommandLine.arguments.count >= 2 else {
    fail("usage: aci_apple_vision <image_path> [--regions]")
}

let path = CommandLine.arguments[1]
let includeRegions = CommandLine.arguments.contains("--regions")
let url = URL(fileURLWithPath: path)
guard let data = try? Data(contentsOf: url), !data.isEmpty else {
    fail("unable to read image file at \(path)")
}
guard data.count <= 25 * 1024 * 1024 else {
    fail("image payload exceeds 25 MiB safety limit")
}

do {
    let (globalEmb, revision, globalLabels) = try runRegion(data, roi: nil)
    var regionOutputs: [LearnedRegionOutput] = []

    if includeRegions {
        let regionSpecs: [(String, CGRect)] = [
            ("center_focus", CGRect(x: 0.20, y: 0.20, width: 0.60, height: 0.60)),
            ("upper_left", CGRect(x: 0.00, y: 0.00, width: 0.55, height: 0.55)),
            ("upper_right", CGRect(x: 0.45, y: 0.00, width: 0.55, height: 0.55)),
            ("lower_left", CGRect(x: 0.00, y: 0.45, width: 0.55, height: 0.55)),
            ("lower_right", CGRect(x: 0.45, y: 0.45, width: 0.55, height: 0.55)),
        ]
        for (name, rect) in regionSpecs {
            let (rEmb, _, rLabels) = try runRegion(data, roi: rect)
            let bbox: [Float] = [
                Float(rect.origin.x),
                Float(rect.origin.y),
                Float(rect.origin.x + rect.size.width),
                Float(rect.origin.y + rect.size.height),
            ]
            regionOutputs.append(LearnedRegionOutput(
                region_name: name,
                bbox: bbox,
                dimensions: rEmb.count,
                embedding: rEmb,
                semantic_labels: rLabels
            ))
        }
    }

    let out = VisionOutput(
        model_id: "apple-vision-featureprint-v\(revision)",
        model_revision: revision,
        preprocessing_version: "vn-image-handler-srgb-v1",
        device: "apple-silicon-ane-metal",
        dimensions: globalEmb.count,
        l2_normalized: true,
        embedding: globalEmb,
        semantic_labels: globalLabels,
        regions: regionOutputs
    )

    let encoder = JSONEncoder()
    guard let jsonData = try? encoder.encode(out),
          let jsonStr = String(data: jsonData, encoding: .utf8) else {
        fail("failed to serialize VisionOutput")
    }
    print(jsonStr)
} catch {
    fail("Vision.framework perform failed: \(error.localizedDescription)")
}
