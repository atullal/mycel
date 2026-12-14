# Mycel documentation

The [public native beta](https://mycel-chat.com/#download) is 0.1.0.
Version 0.1.1 is a private candidate. Behaviour and controls can differ
between releases and the original Tauri client. Use non-sensitive test
conversations until the cryptography and trust layer have had an independent audit.

[Support](https://mycel-chat.com/support/) · [App privacy](https://mycel-chat.com/app-privacy/) · [Terms](https://mycel-chat.com/terms/)

## Using Mycel

| Document | What it covers |
|---|---|
| [User guide](USER_GUIDE.md) | installing the app, adding contacts, messages, files, calls, troubleshooting |
| [Native clients](../apps/README.md) | Apple, Android and Linux builds, signing and migration |
| [Platforms](PLATFORMS.md) | platform support and earlier client tests |
| [Native roadmap](NATIVE_PRODUCTION_ROADMAP.md) | current release status and the historical December review |
| [Configuration](CONFIGURATION.md) | the `mycel` command and every setting |

## How it works

| Document | What it covers |
|---|---|
| [Architecture](ARCHITECTURE.md) | the layers, the vocabulary, the design decisions, status and limitations |
| [Security specification](TRUST.md) | the threat model, keys, membership, encryption formats, limits, what is not defended |
| [Routing](ROUTING.md) | how devices reach each other without a direct link, and the prior work the design draws on |

## Building on Mycel

| Document | What it covers |
|---|---|
| [Runtime API](RUNTIME_API.md) | the commands, events and types an app uses, from Rust, Tauri, HTTP and TypeScript |
| [Rules ABI](RULES_ABI.md) | writing validation rules in WebAssembly |
| [`@mycel/sdk`](../packages/sdk/README.md) | the TypeScript client and React hooks |

## Working on Mycel

| Document | What it covers |
|---|---|
| [Contributing](../CONTRIBUTING.md) | setting up, the checks to run, how changes land |
| [Testing](TESTING.md) | what CI runs, what each suite covers, results of manual and hardware tests |
| [Simulation](SIMULATION.md) | the simulator: method, models, scenarios and findings |
| [Benchmarks](BENCHMARKS.md) | store-and-forward delivery against The ONE's routers on real contact traces |
| [Changelog](../CHANGELOG.md) | what each version contains |
| [Security policy](../SECURITY.md) | reporting a vulnerability |

## Conventions

Section numbers in the security specification, the simulation report and the
benchmark report are stable, because comments in the code cite them
(`TRUST.md §6`). The other documents are linked by heading.

Spelling is British. A figure with a date beside it is a measurement taken on
that date; a figure without one is a constant in the code.
