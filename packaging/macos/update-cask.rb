require "fileutils"
require "json"

tag = ARGV.fetch(0)
release = JSON.parse(STDIN.read)
abort "Expected a published release for #{tag}" unless
  tag.match?(/\Av\d+\.\d+\.\d+\z/) && release.fetch("tag_name") == tag &&
  !release.fetch("draft") && !release.fetch("prerelease")

version = tag.delete_prefix("v")
path = "Casks/marius.rb"
if File.exist?(path)
  current = File.read(path)[/^  version "(.+)"$/, 1]
  abort "Cannot read the current cask version" unless current
  exit if Gem::Version.new(current) > Gem::Version.new(version)
end

def checksum(release, arch)
  name = "Marius-#{arch}.zip"
  asset = release.fetch("assets").find { |item| item.fetch("name") == name }
  digest = asset && asset["digest"]
  abort "Missing SHA-256 for #{name}" unless digest&.match?(/\Asha256:[0-9a-f]{64}\z/)
  digest.delete_prefix("sha256:")
end

cask = <<~CASK
  cask "marius" do
    arch arm: "arm64", intel: "x86_64"

    version "#{version}"
    sha256 arm:   "#{checksum(release, "arm64")}",
           intel: "#{checksum(release, "x86_64")}"

    url "https://github.com/altescy/marius/releases/download/v\#{version}/Marius-\#{arch}.zip"
    name "Marius"
    desc "Native desktop editor for Jupyter notebooks"
    homepage "https://github.com/altescy/marius"

    depends_on macos: :sonoma

    app "Marius.app"

    postflight_steps do
      run "/usr/bin/xattr", args: ["-drs", "com.apple.quarantine", "{{appdir}}/Marius.app"]
    end
  end
CASK

FileUtils.mkdir_p(File.dirname(path))
File.write(path, cask)
