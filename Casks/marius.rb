cask "marius" do
  arch arm: "arm64", intel: "x86_64"

  version "0.2.0"
  sha256 arm:   "d3b77f4272e39bedafbffcecf7437a9154ebf405fd4c92e1e64a879b07704086",
         intel: "abc336edd942d5b8c993b871de237a717d1898869f6cc0067bbd178e83e85715"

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
