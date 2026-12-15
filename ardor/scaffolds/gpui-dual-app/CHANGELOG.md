# Changelog

All notable changes to this project are documented here.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to Semantic Versioning.

## [Unreleased]

## [0.1.0] - 2026-12-15

### Added

- Dual-surface scaffold: framework-free core crate (`ItemStore`),
  GPUI desktop surface (`gpui` / `gpui_platform` `=0.3.0`), and
  ratatui TUI surface (`ratatui` `=0.30.2`) with the same factored
  operations over the same core.
- Headless test batteries for both surfaces and a parity battery
  exercising the core behaviour set through each surface.
- `scripts/check-parity.sh` and `scripts/check-gpui-pin.sh` gate
  scripts.
