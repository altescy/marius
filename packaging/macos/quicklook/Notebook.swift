import Foundation
import ImageIO
import SwiftUI
import UniformTypeIdentifiers

// Only saved, static representations cross into the preview view.
enum Block {
    case markdown(AttributedString)
    case tableRow([AttributedString], header: Bool)
    case code(String, count: Int?, python: Bool)
    case output(String, error: Bool)
    case image(CGImage)
    case notice(String)
}

struct Notebook {
    private typealias Object = [String: Any]
    private static let fileLimit = 16 * 1024 * 1024
    private static let blockLimit = 1_000
    private var remainingText = 200_000
    private var remainingPixels = 8_000_000
    private var remainingImageBytes = fileLimit
    private var blocks: [Block] = []

    static func load(_ url: URL) async throws -> [Block] {
        let file = try FileHandle(forReadingFrom: url)
        defer { try? file.close() }
        let data = try file.read(upToCount: fileLimit + 1) ?? Data()
        return try preview(data)
    }

    static func preview(_ data: Data) throws -> [Block] {
        guard data.count <= fileLimit else {
            return [.notice("Notebook exceeds the 16 MiB Quick Look limit.")]
        }
        guard let root = try JSONSerialization.jsonObject(with: data) as? Object,
              root["nbformat"] as? Int == 4, let cells = root["cells"] as? [Object] else {
            throw CocoaError(.fileReadCorruptFile)
        }
        let metadata = root["metadata"] as? Object
        let language = (metadata?["language_info"] as? Object)?["name"] as? String
            ?? (metadata?["kernelspec"] as? Object)?["language"] as? String
        let python = language?.lowercased() == "python"
        var notebook = Notebook()
        for cell in cells {
            try Task.checkCancellation()
            guard !notebook.full else { break }
            let source = notebook.text(cell["source"])
            switch cell["cell_type"] as? String {
            case "markdown":
                notebook.markdown(source, attachments: cell["attachments"] as? Object)
            case "code":
                let count = cell["execution_count"] as? Int
                notebook.blocks.append(.code(source, count: count, python: python))
                for output in cell["outputs"] as? [Object] ?? [] {
                    guard !notebook.full else { break }
                    notebook.output(output)
                }
            default:
                notebook.blocks.append(.output(source, error: false))
            }
        }
        if notebook.full { notebook.blocks.append(.notice("Preview truncated.")) }
        if notebook.blocks.isEmpty { return [.notice("Empty notebook")] }
        return notebook.blocks
    }

    private var full: Bool { blocks.count >= Self.blockLimit || remainingText <= 0 }

    private static func joined(_ value: Any?) -> String {
        value as? String ?? (value as? [String])?.joined() ?? ""
    }

    private mutating func text(_ value: Any?) -> String {
        let string = Self.joined(value)
        let limit = min(remainingText, 16_384)
        let bytes = string.utf8
        remainingText -= min(bytes.count, limit)
        if bytes.count <= limit { return string }
        var end = bytes.index(bytes.startIndex, offsetBy: limit)
        while end.samePosition(in: string.unicodeScalars) == nil {
            bytes.formIndex(before: &end)
        }
        return String(string.unicodeScalars[..<end]) + "…"
    }

    private mutating func output(_ item: Object) {
        let value: String
        let error: Bool
        switch item["output_type"] as? String {
        case "stream":
            value = text(item["text"])
            error = item["name"] as? String == "stderr"
        case "error":
            let trace = (item["traceback"] as? [String])?.joined(separator: "\n") ?? ""
            let summary = [item["ename"], item["evalue"]].compactMap { $0 as? String }
            value = text(trace.isEmpty ? summary.joined(separator: ": ") : trace)
            error = true
        case "display_data", "execute_result":
            let data = item["data"] as? Object
            if let image = png(data?["image/png"]) {
                blocks.append(.image(image))
                return
            }
            guard let plain = data?["text/plain"] else {
                blocks.append(.notice("No static preview for this output."))
                return
            }
            value = text(plain)
            error = false
        default:
            return
        }
        let clean = value.replacingOccurrences(of: #"\x1B\[[0-?]*[ -/]*[@-~]"#,
                                               with: "", options: .regularExpression)
        blocks.append(.output(clean.trimmingCharacters(in: .newlines), error: error))
    }

    private mutating func png(_ value: Any?) -> CGImage? {
        guard let value, remainingPixels > 0, remainingImageBytes > 0 else { return nil }
        // The same attachment can be referenced many times in one Markdown cell.
        let encoded = Self.joined(value)
        remainingImageBytes -= encoded.utf8.count
        guard remainingImageBytes >= 0,
              let data = Data(base64Encoded: encoded, options: .ignoreUnknownCharacters),
              data.starts(with: [137, 80, 78, 71, 13, 10, 26, 10]),
              let source = CGImageSourceCreateWithData(data as CFData, nil),
              CGImageSourceGetType(source) == UTType.png.identifier as CFString,
              let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let w = info[kCGImagePropertyPixelWidth] as? Int,
              let h = info[kCGImagePropertyPixelHeight] as? Int,
              w > 0, h > 0, w <= 16_000_000 / h else { return nil }

        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceThumbnailMaxPixelSize: min(1600, Int(Double(remainingPixels).squareRoot())),
            kCGImageSourceShouldCacheImmediately: true,
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
        else { return nil }
        remainingPixels -= image.width * image.height
        return image
    }

    private mutating func markdown(_ source: String, attachments: Object?) {
        guard var document = try? AttributedString(markdown: source) else {
            blocks.append(.markdown(AttributedString(source)))
            return
        }
        document.link = nil
        var lastRow: Int?
        for (intent, range) in document.runs[\.presentationIntent] {
            guard blocks.count < Self.blockLimit else { break }
            var paragraph = AttributedString(document[range])
            paragraph.presentationIntent = nil
            let components = intent?.components ?? []
            // Foundation omits empty cells. Keep the original column positions.
            if components.count >= 3, case .tableCell(let column) = components[0].kind,
               case .table(let columns) = components[2].kind, columns.count <= 12,
               columns.indices.contains(column) {
                var row = Array(repeating: AttributedString(), count: columns.count)
                if lastRow == components[1].identity, case .tableRow(let cells, _) = blocks.last {
                    blocks.removeLast()
                    row = cells
                }
                paragraph.imageURL = nil
                row[column] = paragraph
                lastRow = components[1].identity
                blocks.append(.tableRow(row, header: components[1].kind == .tableHeaderRow))
                continue
            }
            for (url, span) in paragraph.runs[\.imageURL] {
                guard blocks.count < Self.blockLimit else { return }
                if let url, url.scheme == "attachment",
                   let name = url.absoluteString.dropFirst("attachment:".count).removingPercentEncoding,
                   let attachment = attachments?[name] as? Object,
                   let image = png(attachment["image/png"]) {
                    blocks.append(.image(image))
                    continue
                }
                var text = AttributedString(paragraph[span])
                text.imageURL = nil
                if url != nil && String(text.characters) == "\u{FFFC}" {
                    text = AttributedString("[Image]")
                }
                for component in components {
                    switch component.kind {
                    case .header(let level):
                        text.font = .system(size: max(15, 28 - CGFloat(level) * 3), weight: .bold)
                    case .codeBlock:
                        text.inlinePresentationIntent = .code
                    case .listItem(let ordinal):
                        let ordered = components.contains { $0.kind == .orderedList }
                        text = AttributedString(ordered ? "\(ordinal).  " : "•  ") + text
                    case .blockQuote:
                        text = AttributedString("│  ") + text
                    default:
                        break
                    }
                }
                blocks.append(.markdown(text))
            }
        }
    }
}
