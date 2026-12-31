import QuickLookUI
import SwiftUI

final class PreviewViewController: NSViewController, QLPreviewingController {
    private let preview = NSHostingView(rootView: NotebookView(blocks: []))

    override func loadView() {
        preferredContentSize = NSSize(width: 800, height: 680)
        preview.frame = NSRect(origin: .zero, size: preferredContentSize)
        view = preview
    }

    func preparePreviewOfFile(at url: URL) async throws {
        preview.rootView = NotebookView(blocks: try await Notebook.load(url))
    }
}

struct NotebookView: View {
    let blocks: [Block]

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 12) {
                ForEach(blocks.indices, id: \.self) { index in
                    content(blocks[index])
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(20)
        }
        .font(.system(size: 15))
        .lineSpacing(3)
        .textSelection(.enabled)
        .background(Color(nsColor: .textBackgroundColor))
    }

    @ViewBuilder
    private func content(_ block: Block) -> some View {
        switch block {
        case .markdown(let paragraph):
            Text(paragraph)
        case let .tableRow(cells, header):
            HStack(alignment: .top) {
                ForEach(cells.indices, id: \.self) { index in
                    Text(cells[index]).frame(maxWidth: .infinity, alignment: .leading)
                }
            }
            .fontWeight(header ? .semibold : .regular)
            .padding(.horizontal, 8)
        case let .code(source, count, python):
            HStack(alignment: .top, spacing: 12) {
                Text("[\(count.map(String.init) ?? " ")]")
                    .foregroundStyle(.secondary)
                Text(python ? Self.highlight(source) : AttributedString(source))
            }
            .font(.system(size: 13, design: .monospaced))
            .padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(.primary.opacity(0.055), in: RoundedRectangle(cornerRadius: 8))
            .padding(.top, 4)
        case let .output(text, error):
            Text(verbatim: text)
                .font(.system(size: 13, design: .monospaced))
                .foregroundStyle(error ? Color.red : Color.primary)
                .padding(.horizontal, 12)
        case .image(let image):
            Image(decorative: image, scale: 1)
                .resizable()
                .scaledToFit()
                .frame(maxWidth: CGFloat(image.width))
                .frame(maxWidth: .infinity)
        case .notice(let message):
            Text(verbatim: message).foregroundStyle(.secondary)
        }
    }

    // Keep the source verbatim even for incomplete Python and notebook magics.
    private static let tokens = try! NSRegularExpression(pattern:
        ##"#[^\n]*|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|\b(?:False|None|True|and|as|assert|async|await|break|class|continue|def|del|elif|else|except|finally|for|from|global|if|import|in|is|lambda|nonlocal|not|or|pass|raise|return|try|while|with|yield)\b"##)

    private static func highlight(_ source: String) -> AttributedString {
        var result = AttributedString(source)
        guard source.utf8.count <= 4_096 else { return result }
        for token in tokens.matches(in: source, range: NSRange(source.startIndex..., in: source)) {
            guard let range = Range(token.range, in: result) else { continue }
            switch result.characters[range.lowerBound] {
            case "#": result[range].foregroundColor = .secondary
            case "'", "\"": result[range].foregroundColor = Color(nsColor: .systemBrown)
            default: result[range].foregroundColor = Color(nsColor: .systemIndigo)
            }
        }
        return result
    }
}
