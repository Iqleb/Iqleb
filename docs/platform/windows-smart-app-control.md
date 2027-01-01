# `cargo` or `rustup` blocked by Smart App Control (Windows 11)

This page explains how to recognize that Smart App Control blocks the Rust toolchain when you build Iqleb on Windows 11, and what you can do about it. For the release files of Iqleb, see [Iqleb's own binaries](#iqlebs-own-binaries).

## Symptom

Running any `cargo` command (including `cargo --version`) fails with:

```
error: command failed: 'cargo': Eine Anwendungssteuerungsrichtlinie hat diese Datei blockiert. (os error 4551)
```

The message is in the display language of Windows. In English it says "An application control policy has blocked this file."

## Cause

Smart App Control (SAC) is a system-wide security feature of Windows 11, layered on top of Windows Defender Application Control (WDAC). It refuses to run an unsigned executable that it does not yet trust.

The Rust toolchain binaries that `rustup` installs (`rustc.exe`, `cargo.exe` and others) are not Authenticode-signed. On a device with Smart App Control turned on, they are blocked the first time you try to run them. The cause is not a defect in this repository, in `cargo` or in `rustup`, and it affects Rust builds of any project on such a device.

## Confirming this is the cause

1. Rule out a simpler cause first. Check whether the file is flagged as downloaded from the internet ("Mark of the Web"):

   ```powershell
   Get-Content -Path "$env:USERPROFILE\.cargo\bin\cargo.exe" -Stream Zone.Identifier
   ```

   If this returns a zone identifier, right-click the file, open Properties, select "Unblock" and retry. In most `rustup` setups this stream is not present, and the Code Integrity log in step 3 is the real signal.

2. Check the state of Smart App Control (PowerShell):

   ```powershell
   Get-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy" -Name "VerifiedAndReputablePolicyState"
   ```

   | Value | Mode | Blocks `cargo` |
   |---|---|---|
   | `0` | Off | No |
   | `1` | On (enforced) | Yes |
   | `2` | Evaluation | No: a file with an invalid signature is not blocked |

   Microsoft documents the values in [Test your app with Smart App Control](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/test-your-app-with-smart-app-control).

3. Check the Code Integrity event log for a block that names your cargo path. In Event Viewer, open Applications and Services Logs → Microsoft → Windows → CodeIntegrity → Operational, or use PowerShell:

   ```powershell
   Get-WinEvent -LogName "Microsoft-Windows-CodeIntegrity/Operational" -MaxEvents 200 |
     Where-Object { $_.Message -match "cargo" } |
     Select-Object -First 5 TimeCreated, Id, Message | Format-List
   ```

   Event ID 3077 or 3033 with a message like "did not meet the Enterprise signing level requirements or violated code integrity policy (Policy ID: ...)" confirms that Smart App Control blocks `cargo.exe`, not your antivirus or a corrupted installation.

## The fix

In enforced mode, Smart App Control has no list of allowed apps. Unlike in a normal antivirus or EDR product, you cannot add `cargo.exe` as an exception. The only supported remedy is to turn Smart App Control off.

Read [Turning it on again](#turning-it-on-again) before you do this. On a managed or corporate device, ask your IT or security team instead, because organizational policy may enforce Smart App Control.

1. Open Settings → Privacy & security → Windows Security → App & browser control → Smart App Control settings.
2. Set it to Off.
3. Reboot if prompted.

### Turning it on again

Turning Smart App Control off may be a one-way switch, so do it deliberately and only on a machine where you accept that trade-off, such as a personal development machine.

Microsoft's [Smart App Control FAQ](https://support.microsoft.com/en-us/windows/smart-app-control-frequently-asked-questions-285ea03d-fa88-4d56-882e-6698afdb7003) (read on 2026-12-31) says that "recent Windows updates" allow it to be turned on again without a clean installation, and does not name the updates. Without them, or with optional diagnostic data turned off, it needs a reset or a clean installation. Turning it on again has not been tested for this page.

### What does not help

- Signing the toolchain: the Rust project does not Authenticode-sign `rustc` and `cargo`, and individual contributors cannot do it.
- WSL2: it avoids Smart App Control, but the shell extension and the MSIX tooling of this repository must build as native Windows binaries. WSL2 would only add a second toolchain.

## Verifying the fix

`cargo --version` now prints a version number instead of the
application-control error.

## Iqleb's own binaries

Smart App Control can also block the released Windows files of Iqleb when they are not signed. They are meant to be Authenticode-signed, so that it does not block them for users.

- Signing is [not set up yet](../engineering/releases.md).
- v0.1.0 is the exception: its Windows files are not signed, so Smart App Control may block them.
- A later release is published only when its Windows files are signed; see [the signature gate](../engineering/releases/verification-and-signing.md#the-signature-gate).
