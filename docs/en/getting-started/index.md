# Getting started

This section is for installing Wayloop and running it on a first project. Wayloop has no
release yet: build it from source with Rust stable.

```console
$ git clone https://github.com/salvo8519/wayloop.git
$ cd wayloop
$ cargo build --release -p wayloop-cli
```

The binary is `target/release/wayloop`. At the root of a git repository, at an interactive
terminal, `wayloop init --run-by @your-handle` writes a guide `wayloop.toml`; fill the keys it
lists in `to_fill` and run it again to create the structure of the project and its ledger
([wayloop init](../reference/init.md)). Then `wayloop validate` checks the briefs,
specifications and roadmap of the project ([wayloop validate](../reference/validate.md)).

The work towards the first release is in the [roadmap](../project/roadmap.md).
