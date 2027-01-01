# Windows 11 architecture: `IExplorerCommand` + sparse MSIX

This section describes how "Convert with Iqleb" gets into the compact right-click menu of Windows 11. The code is complete. What is missing is a signed release build; see [Development and CI without the release certificate](5-windows-11-architecture-iexplorercommand--sparse-msix/8-development-and-ci-without-the-release-certificate.md#development-and-ci-without-the-release-certificate).

For manual validation, see the [testing guide](../win11-testing-guide.md) (functional checks) and [lifecycle testing](../win11-lifecycle-testing.md) (install, uninstall and upgrade).

## Sections

- [Why classic registry verbs can't appear in the compact menu](5-windows-11-architecture-iexplorercommand--sparse-msix/1-why-classic-registry-verbs-cant-appear-in-the.md)
- [Target architecture](5-windows-11-architecture-iexplorercommand--sparse-msix/2-target-architecture.md)
- [The `IExplorerCommand` handler](5-windows-11-architecture-iexplorercommand--sparse-msix/3-the-iexplorercommand-handler.md)
- [Sparse MSIX packaging ("package with external location")](5-windows-11-architecture-iexplorercommand--sparse-msix/4-sparse-msix-packaging-package-with-external.md)
- [Package identity, AUMID, and toast branding](5-windows-11-architecture-iexplorercommand--sparse-msix/5-package-identity-aumid-and-toast-branding.md)
- [Coexistence with the HKCU verbs (Win10 vs Win11)](5-windows-11-architecture-iexplorercommand--sparse-msix/6-coexistence-with-the-hkcu-verbs-win10-vs-win11.md)
- [Registration lifecycle in the installer](5-windows-11-architecture-iexplorercommand--sparse-msix/7-registration-lifecycle-in-the-future-installer.md)
- [Development and CI without the release certificate](5-windows-11-architecture-iexplorercommand--sparse-msix/8-development-and-ci-without-the-release-certificate.md)
- [References](5-windows-11-architecture-iexplorercommand--sparse-msix/9-references.md)
