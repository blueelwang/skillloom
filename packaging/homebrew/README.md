# Homebrew Tap Setup for SkillLoom

This directory contains ready-to-publish Homebrew definitions with verified `v0.1.0` SHA-256 checksums:

- `Formula/skillloom.rb` — `skillloom` CLI (macOS Apple Silicon, macOS Intel, Linux x86_64)
- `Casks/skillloom.rb` — `SkillLoom.app` Desktop Menubar App (macOS Apple Silicon & Intel)

## How to Publish (`github.com/blueelwang/homebrew-tap`)

1. Create a new public GitHub repository named **`homebrew-tap`** under your GitHub account (`blueelwang/homebrew-tap`).
2. Copy `Formula/` and `Casks/` into that repository and push to `main`:

```bash
mkdir -p ~/dev/homebrew-tap
cp -R packaging/homebrew/Formula packaging/homebrew/Casks ~/dev/homebrew-tap/
cd ~/dev/homebrew-tap
git init -b main
git add Formula/skillloom.rb Casks/skillloom.rb
git commit -m "feat: add skillloom v0.1.0 formula and cask"
git remote add origin git@github.com:blueelwang/homebrew-tap.git
git push -u origin main
```

3. Once pushed, anyone on macOS/Linux can install SkillLoom in one line:

```bash
# CLI
brew install blueelwang/tap/skillloom

# Desktop App (macOS, skips Gatekeeper warning on unsigned open-source build)
brew install --cask --no-quarantine blueelwang/tap/skillloom
```
