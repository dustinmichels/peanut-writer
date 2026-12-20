# Homebrew cask for dustinmichels/tap (Casks/peanut-writer.rb in dustinmichels/homebrew-tap).
# packaging/release.sh fills in version and sha256.
cask "peanut-writer" do
  version "0.0.0"
  sha256 :no_check

  url "https://github.com/dustinmichels/peanut-writer/releases/download/v#{version}/Peanut-Writer.dmg"
  name "Peanut Writer"
  desc "Word processor that writes Markdown, with Typst preview and PDF and Word export"
  homepage "https://dustinmichels.github.io/peanut-writer/"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  depends_on macos: ">= :ventura"
  depends_on arch: :arm64

  app "Peanut Writer.app"
  binary "#{appdir}/Peanut Writer.app/Contents/MacOS/pw"

  uninstall quit: "com.dustinmichels.peanutwriter"

  zap trash: [
    "~/Library/Application Support/Peanut Writer GPUI",
    "~/Library/Caches/com.dustinmichels.peanutwriter",
  ]
end
