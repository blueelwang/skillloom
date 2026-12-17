cask "skillloom" do
  arch arm: "aarch64", intel: "x64"

  version "0.1.0"
  sha256 arm:   "221833cb1a2e661e09255c12e217b3b194941a8eabc71abede524ce1d6daa86a",
         intel: "cfded0eef2c2f17152ad6471974660706d204e526a9546148a34c3d966ebfd4c"

  url "https://github.com/blueelwang/skillloom/releases/download/v#{version}/SkillLoom_#{version}_#{arch}.dmg"
  name "SkillLoom"
  desc "Single source of truth & token-budget manager for AI coding agent skills"
  homepage "https://github.com/blueelwang/skillloom"

  livecheck do
    url :url
    strategy :github_latest
  end

  app "SkillLoom.app"

  zap trash: [
    "~/Library/Application Support/dev.skillloom.desktop",
    "~/Library/Caches/dev.skillloom.desktop",
    "~/Library/Preferences/dev.skillloom.desktop.plist",
    "~/Library/Saved Application State/dev.skillloom.desktop.savedState",
  ]

  caveats <<~EOS
    SkillLoom is currently unsigned. If macOS Gatekeeper blocks opening the app, run:
      xattr -cr /Applications/SkillLoom.app
    Or install directly with:
      brew install --cask --no-quarantine blueelwang/tap/skillloom
  EOS
end
