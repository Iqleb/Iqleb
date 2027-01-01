use super::*;

pub(crate) fn pad_version(version: &str) -> Result<String, String> {
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() > 4 {
        return Err(format!("version '{version}' must have 1 to 4 dotted parts"));
    }
    let mut numbers = Vec::with_capacity(4);
    for part in &parts {
        let n: u16 = part
            .parse()
            .map_err(|_| format!("version part '{part}' in '{version}' isn't a number 0-65535"))?;
        numbers.push(n.to_string());
    }
    while numbers.len() < 4 {
        numbers.push("0".to_string());
    }
    Ok(numbers.join("."))
}

pub(crate) fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub(crate) fn item_types_xml() -> String {
    INPUT_EXTENSIONS
        .iter()
        .chain(COMPRESSION_EXTENSIONS)
        .map(|ext| {
            format!(
                r#"            <desktop5:ItemType Type=".{ext}">
              <desktop5:Verb Id="ConvertWithIqleb" Clsid="{CLSID_IQLEB_CONVERT_COMMAND}" />
            </desktop5:ItemType>"#
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn manifest_xml(publisher: &str, version: &str, arch: &str) -> String {
    let publisher = xml_escape(publisher);
    let item_types = item_types_xml();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<Package
  xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
  xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
  xmlns:uap10="http://schemas.microsoft.com/appx/manifest/uap/windows10/10"
  xmlns:com="http://schemas.microsoft.com/appx/manifest/com/windows10"
  xmlns:desktop4="http://schemas.microsoft.com/appx/manifest/desktop/windows10/4"
  xmlns:desktop5="http://schemas.microsoft.com/appx/manifest/desktop/windows10/5"
  xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
  IgnorableNamespaces="uap uap10 com desktop4 desktop5 rescap">

  <Identity Name="{PACKAGE_NAME}" ProcessorArchitecture="{arch}"
            Publisher="{publisher}"
            Version="{version}" />

  <Properties>
    <DisplayName>Iqleb</DisplayName>
    <PublisherDisplayName>Iqleb</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
    <uap10:AllowExternalContent>true</uap10:AllowExternalContent>
  </Properties>

  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop"
                        MinVersion="10.0.19041.0"
                        MaxVersionTested="10.0.22621.0" />
  </Dependencies>

  <Resources><Resource Language="en-us" /></Resources>

  <Capabilities>
    <rescap:Capability Name="runFullTrust" />
    <rescap:Capability Name="unvirtualizedResources" />
  </Capabilities>

  <Applications>
    <Application Id="{APPLICATION_ID}" Executable="{APP_EXE_FILE}"
                 uap10:TrustLevel="mediumIL"
                 uap10:RuntimeBehavior="win32App">
      <uap:VisualElements DisplayName="Iqleb"
                          Description="Convert data files on your machine"
                          BackgroundColor="transparent"
                          Square150x150Logo="Assets\Square150x150Logo.png"
                          Square44x44Logo="Assets\Square44x44Logo.png" />
      <Extensions>
        <com:Extension Category="windows.comServer">
          <com:ComServer>
            <com:SurrogateServer DisplayName="Iqleb context menu">
              <com:Class Id="{CLSID_IQLEB_CONVERT_COMMAND}"
                         Path="{SHELL_EXT_DLL_FILE}"
                         ThreadingModel="STA" />
            </com:SurrogateServer>
          </com:ComServer>
        </com:Extension>
        <desktop4:Extension Category="windows.fileExplorerContextMenus">
          <desktop4:FileExplorerContextMenus>
{item_types}
          </desktop4:FileExplorerContextMenus>
        </desktop4:Extension>
      </Extensions>
    </Application>
  </Applications>
</Package>
"#
    )
}
