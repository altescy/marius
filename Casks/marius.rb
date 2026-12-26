cask "marius" do
  arch arm: "arm64", intel: "x86_64"

  version "0.1.0"
  sha256 arm:   "aaf9728e247727a0323e3b28acaface39a4add6a4a215e35cd8ea339891aa59b",
         intel: "9f4bc0e45c1693ca296f8bffea7c18d95f302adc6c9f5da760d864489b37d0f8"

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
