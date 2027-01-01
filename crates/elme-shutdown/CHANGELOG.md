# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.3.2](https://github.com/kylekingcdn/elme-rs/compare/elme-shutdown-v0.3.1...elme-shutdown-v0.3.2) - 2027-01-01

### Chore

- bump version

### Feat

- *(shutdown)* decrease remaining task log level

### Fix

- *(shutdown)* drop instance unregistered level
- *(shutdown)* sporadic timeout short-circuit fix

### Refactor

- *(shutdown)* disable unused register msg

## [0.3.1](https://github.com/kylekingcdn/elme-rs/compare/elme-shutdown-v0.3.0...elme-shutdown-v0.3.1) - 2026-12-01

### Chore

- update Cargo.toml dependencies

## [0.3.0](https://github.com/kylekingcdn/elme-rs/compare/elme-shutdown-v0.2.3...elme-shutdown-v0.3.0) - 2026-11-22

### Chore

- bump lib-conf

### Fix

- *(shutdown)* teardown delay when no tasks active
- use as_deref()
