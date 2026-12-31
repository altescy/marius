cask "marius" do
  arch arm: "arm64", intel: "x86_64"

  version "0.3.0"
  sha256 arm:   "537bb560449b24e677ac0889c679e8b7b9e0d3c2e5bcec1ba3ea90ef08f761ec",
         intel: "9b4f34925ca9fd02db5a6fb9572e38d0e52db5b1da0dd30e84ab13d355ceb4ae"

  url "https://github.com/altescy/marius/releases/download/v#{version}/Marius-#{arch}.zip"
  name "Marius"
  desc "Native desktop editor for Jupyter notebooks"
  homepage "https://github.com/altescy/marius"

  depends_on macos: :sonoma

  app "Marius.app"

  postflight_steps do
    run "/usr/bin/xattr", args: ["-drs", "com.apple.quarantine", "{{appdir}}/Marius.app"]
  end
end
