import Foundation

// Run with swiftc in the macOS CI job, independently of Finder registration.
let pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
let fixture = #"""
{
  "nbformat": 4,
  "metadata": {"kernelspec": {"language": "python"}},
  "cells": [
    {"cell_type":"markdown", "source":["# Title\n", "**Read** [more](https://example.org)\n\n",
      "![pixel](attachment:dot.png)\n\n![remote](https://example.org/image.png)"],
      "attachments":{"dot.png":{"image/png":"\#(pixel)"}}},
    {"cell_type":"code", "source":["print('こんにちは')\n", "2+2"], "execution_count":3, "outputs":[
      {"output_type":"stream","name":"stdout","text":["こん","にちは\n"]},
      {"output_type":"stream","name":"stderr","text":"warning"},
      {"output_type":"execute_result","data":{"text/plain":["4"],"text/html":"<script>bad()</script>"}},
      {"output_type":"display_data","data":{"image/png":["\#(pixel)\n"],"text/plain":"fallback"}},
      {"output_type":"display_data","data":{"image/png":"bad","text/plain":"fallback"}},
      {"output_type":"display_data","data":{"text/html":"<img src='file:///tmp/test'>"}},
      {"output_type":"error","traceback":["\u001b[31mError\u001b[0m","line 1"]}
    ]}
  ]
}
"""#
let blocks = try Notebook.preview(Data(fixture.utf8))
precondition(blocks.count == 12)
guard case .markdown(let title) = blocks[0], String(title.characters) == "Title",
      case .markdown(let body) = blocks[1], String(body.characters) == "Read more",
      body.runs.allSatisfy({ $0.link == nil }),
      case .image(let dot) = blocks[2], dot.width == 1,
      case .markdown(let remote) = blocks[3], remote.runs.allSatisfy({ $0.imageURL == nil }),
      case .code("print('こんにちは')\n2+2", 3, true) = blocks[4],
      case .output("こんにちは", false) = blocks[5],
      case .output("warning", true) = blocks[6],
      case .output("4", false) = blocks[7],
      case .image(let result) = blocks[8], result.height == 1,
      case .output("fallback", false) = blocks[9],
      case .notice = blocks[10],
      case .output("Error\nline 1", true) = blocks[11]
else { fatalError("Unexpected notebook preview") }

for invalid in ["{", "{}", #"{"nbformat":3,"cells":[]}"#] {
    precondition((try? Notebook.preview(Data(invalid.utf8))) == nil)
}
let large = try Notebook.preview(Data(count: 16 * 1024 * 1024 + 1))
guard case .notice = large.first else { fatalError("Expected file size limit") }
let longCell = ["cell_type": "code", "source": String(repeating: "あ", count: 6_000)]
let many = try JSONSerialization.data(withJSONObject: [
    "nbformat": 4, "cells": Array(repeating: longCell, count: 20),
])
let limited = try Notebook.preview(many)
guard case .code(let code, nil, false) = limited.first, code.hasSuffix("あ…"),
      limited.count < 20, case .notice = limited.last
else { fatalError("Expected text limits") }

let table = try Notebook.preview(Data(#"""
{"nbformat":4,"cells":[{"cell_type":"markdown","source":"| A | B |\n|---|---|\n| | 1 |"}]}
"""#.utf8))
guard case .tableRow(_, true) = table.first, case .tableRow(let row, false) = table.last,
      row[0].characters.isEmpty, String(row[1].characters) == "1"
else { fatalError("Expected a table with an empty first column") }
