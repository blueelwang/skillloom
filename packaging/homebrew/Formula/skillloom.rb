class Skillloom < Formula
  desc "Single source of truth & token-budget manager for AI coding agent skills"
  homepage "https://github.com/blueelwang/skillloom"
  version "0.1.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/blueelwang/skillloom/releases/download/v#{version}/skillloom-v#{version}-aarch64-apple-darwin.tar.gz"
      sha256 "1798ebe24595aeb6fa53f8ba9da70bb99a10a8c54c215ab1083aea0ac7a47cee"
    end
    on_intel do
      url "https://github.com/blueelwang/skillloom/releases/download/v#{version}/skillloom-v#{version}-x86_64-apple-darwin.tar.gz"
      sha256 "8243297c74025afed16b848045fda207131d52d14cafdc20065addd2d125887f"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/blueelwang/skillloom/releases/download/v#{version}/skillloom-v#{version}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "3704f6ec76b3240d4b76ffb71ffa8ec0817e03d3b9f96587fd4d747f1743fa1f"
    end
  end

  def install
    bin.install "skillloom"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/skillloom --version")
  end
end
