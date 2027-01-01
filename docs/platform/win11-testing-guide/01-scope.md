# Scope

Registration in a real Explorer shell can only be tested on Windows itself. This
guide covers:

- installing the toolchain
- creating a local-only test certificate, which is not the
  [release certificate](../windows-context-menu/5-windows-11-architecture-iexplorercommand--sparse-msix/8-development-and-ci-without-the-release-certificate.md#development-and-ci-without-the-release-certificate)
- building and packaging
- registering the menu and testing it
- rolling everything back

## Time

The first setup takes 45 to 90 minutes, mostly for the toolchain. A re-test takes
5 to 10 minutes.

## Risk

The guide loads a new COM DLL into every Explorer window. A bug could freeze or
crash Explorer. That is not a data-loss risk, because Windows restarts Explorer
automatically, but a restore point lets you undo such a problem easily.
