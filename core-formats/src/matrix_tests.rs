use crate::*;

#[test]
fn allowed_outputs_never_share_an_extension_for_one_input() {
    for ext in INPUT_EXTENSIONS {
        let input = InputFormat::from_extension(ext).expect("registered extension");
        let mut seen = std::collections::HashSet::new();
        for candidate in allowed_outputs(input) {
            assert!(
                seen.insert(candidate.extension()),
                "{input:?} offers two outputs sharing .{}",
                candidate.extension()
            );
        }
    }
}

#[test]
fn allowed_outputs_is_an_in_order_subsequence_of_all_for_every_input() {
    for ext in INPUT_EXTENSIONS {
        let input = InputFormat::from_extension(ext).unwrap();
        let allowed = allowed_outputs(input);
        let mut all = OutputFormat::ALL.iter();
        for to in allowed {
            assert!(
                all.any(|candidate| candidate == to),
                "{to:?} out of engine order in allowed_outputs({input:?})"
            );
        }
    }
}

const UNLISTED_EXTENSIONS: [&str; 7] = [
    "dat",
    "html-tables",
    "fb2.zip",
    "tar.gz",
    "tar.zst",
    "tar.xz",
    "tar.bz2",
];

fn spellings(resolves: impl Fn(&str) -> bool) -> String {
    INPUT_EXTENSIONS
        .iter()
        .chain(&UNLISTED_EXTENSIONS)
        .copied()
        .filter(|ext| resolves(ext))
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn the_matrix_is_unchanged_by_families() {
    const FROZEN: &str = "\
Csv Tabular 'CSV' [csv] compressed -> parquet,arrow,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*,pdf*
Tsv Tabular 'TSV' [tsv] compressed -> parquet,arrow,csv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*,pdf*
Psv Tabular 'PSV' [psv] compressed -> parquet,arrow,csv,tsv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Txt Tabular 'delimited text' [txt] compressed -> parquet,arrow,csv,tsv,psv,json,jsonl,msgpack,bson,cbor,xlsx,ods
PlainText Document 'plain text document' [] compressed -> docx,markdown,html,epub,odt
Json Tabular 'JSON' [json] compressed -> parquet,arrow,csv,tsv,psv,delimited-text,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Jsonl Tabular 'JSONL' [jsonl,ndjson] compressed -> parquet,arrow,csv,tsv,psv,delimited-text,json,msgpack,bson,cbor,xlsx,ods,markdown*
Msgpack Tabular 'MessagePack' [msgpack,mpk] -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,bson,cbor,xlsx,ods,markdown*
Bson Tabular 'BSON' [bson] -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,cbor,xlsx,ods,markdown*
Cbor Tabular 'CBOR' [cbor] -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,xlsx,ods,markdown*
Xlsx Tabular 'Excel (xlsx)' [xlsx,xlsm,xltx,xltm,xlam] workbook sheets -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,ods,markdown*,pdf*
Xls Tabular 'Excel (xls)' [xls] input-only workbook sheets -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*,pdf*
Xlsb Tabular 'Excel (xlsb)' [xlsb] input-only workbook sheets -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*,pdf*
Ods Tabular 'OpenDocument Spreadsheet' [ods] workbook sheets -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,markdown*,pdf*
Pdf Document 'PDF document' [pdf] -> parquet*,arrow*,csv*,tsv*,psv*,json*,jsonl*,xlsx*,ods*,docx,markdown,plain-text,html,epub*,pptx*
Docx Document 'DOCX document' [docx] -> markdown,plain-text,html,epub,odt
Markdown Document 'Markdown document' [md,markdown] -> docx,plain-text,html,epub,odt
Rtf Document 'RTF document' [rtf] input-only -> docx,markdown,plain-text
Rtfd Document 'RTFD document bundle' [rtfd] input-only -> docx*,markdown*,plain-text*
TextClipping Document 'macOS text clipping' [textclipping] input-only -> docx*,markdown*,plain-text*
Html Document 'HTML document' [html,htm] -> docx,markdown,plain-text
Asciidoc Document 'AsciiDoc document' [adoc,asciidoc] input-only -> docx*,markdown*,plain-text*,html*
Rst Document 'reStructuredText document' [rst] input-only -> docx*,markdown*,plain-text*,html*
Epub Document 'EPUB book' [epub] -> docx,markdown,plain-text,html
Odt Document 'ODT document' [odt] -> docx,markdown,plain-text
Fb2 Document 'FictionBook book' [fb2,fb2.zip] input-only -> docx,markdown,plain-text
Ipynb Document 'Jupyter notebook' [ipynb] input-only -> markdown,plain-text,html
Eml Document 'EML mail message' [eml] input-only -> markdown*,plain-text*,html*
Mbox Document 'MBOX mailbox' [mbox] input-only sheets -> markdown*,plain-text*,html*
Parquet Tabular 'Parquet' [parquet] -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Avro Tabular 'Avro' [avro] input-only -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Orc Tabular 'ORC' [orc] input-only -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Arrow Tabular 'Arrow IPC (Feather)' [arrow,feather] -> parquet,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Sqlite Tabular 'SQLite' [db,sqlite,sqlite3] input-only sheets -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Vcard Tabular 'vCard' [vcf,vcard] input-only -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Icalendar Tabular 'iCalendar' [ics,ical,icalendar] input-only sheets -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Dbf Tabular 'dBase (DBF)' [dbf] input-only -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Fwf Tabular 'fixed-width text' [fwf,dat] input-only -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Stata Tabular 'Stata' [dta] input-only -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Xpt Tabular 'SAS transport' [xpt] input-only sheets -> parquet*,arrow*,csv*,tsv*,psv*,delimited-text*,json*,jsonl*,msgpack*,bson*,cbor*,xlsx*,ods*,markdown*
Xml Tabular 'XML records' [xml] input-only sheets -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
HtmlTables Tabular 'HTML tables' [html-tables] input-only sheets -> parquet,arrow,csv,tsv,psv,delimited-text,json,jsonl,msgpack,bson,cbor,xlsx,ods,markdown*
Geojson Tabular 'GeoJSON' [geojson] -> parquet*,arrow*,csv*,tsv*,psv*,delimited-text*,json*,jsonl*,msgpack*,bson*,cbor*,xlsx*,ods*,geojson*,gpx*,kml*,kmz*,markdown*
Gpx Tabular 'GPX' [gpx] sheets -> parquet*,arrow*,csv*,tsv*,psv*,delimited-text*,json*,jsonl*,msgpack*,bson*,cbor*,xlsx*,ods*,geojson*,gpx*,kml*,kmz*,markdown*
Kml Tabular 'KML' [kml] -> parquet*,arrow*,csv*,tsv*,psv*,delimited-text*,json*,jsonl*,msgpack*,bson*,cbor*,xlsx*,ods*,geojson*,gpx*,kml*,kmz*,markdown*
Kmz Tabular 'KMZ' [kmz] -> parquet*,arrow*,csv*,tsv*,psv*,delimited-text*,json*,jsonl*,msgpack*,bson*,cbor*,xlsx*,ods*,geojson*,gpx*,kml*,kmz*,markdown*
Shapefile Tabular 'Esri Shapefile' [shp] input-only -> parquet*,arrow*,csv*,tsv*,psv*,delimited-text*,json*,jsonl*,msgpack*,bson*,cbor*,xlsx*,ods*,geojson*,gpx*,kml*,kmz*,markdown*
Geopackage Tabular 'GeoPackage' [gpkg] input-only sheets -> parquet*,arrow*,csv*,tsv*,psv*,delimited-text*,json*,jsonl*,msgpack*,bson*,cbor*,xlsx*,ods*,geojson*,gpx*,kml*,kmz*,markdown*
Png Image 'PNG' [png] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Jpeg Image 'JPEG' [jpg,jpeg,jfif] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Bmp Image 'BMP' [bmp] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Tiff Image 'TIFF' [tif,tiff] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Webp Image 'WebP' [webp] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Gif Image 'GIF' [gif] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Tga Image 'TGA' [tga] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Pnm Image 'PNM' [pbm,pgm,ppm,pnm,pam] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Qoi Image 'QOI' [qoi] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Ico Image 'ICO' [ico] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Icns Image 'ICNS' [icns] -> png,jpg,bmp,tiff,webp,gif,tga,pnm,qoi,ico,icns,pdf
Wav Audio 'WAV' [wav,wave] -> wav,aiff,flac*,m4a*,caf*,au*
Aiff Audio 'AIFF' [aiff,aif,aifc] -> wav,aiff,flac*,m4a*,caf*,au*
Flac Audio 'FLAC' [flac] -> wav*,aiff*,flac*,m4a*,caf*,au*
Mp3 Audio 'MP3' [mp3] input-only -> wav*,aiff*,flac*,m4a*,caf*,au*
OggVorbis Audio 'Ogg Vorbis' [ogg,oga] input-only -> wav*,aiff*,flac*,m4a*,caf*,au*
M4a Audio 'M4A' [m4a] -> wav*,aiff*,flac*,m4a*,caf*,au*
Caf Audio 'CAF' [caf] -> wav*,aiff*,flac*,m4a*,caf*,au*
Au Audio 'AU' [au,snd] -> wav*,aiff*,flac*,m4a*,caf*,au*
Svg Image 'SVG' [svg] input-only -> png*,pdf*
Psd Image 'PSD' [psd,psb] input-only -> png*,jpg*,bmp*,tiff*,webp*,gif*,tga*,pnm*,qoi*,ico*,icns*,pdf*
Raw Image 'camera RAW' [dng,cr2,cr3,nef,nrw,pef,srw] input-only -> png*,jpg*,bmp*,tiff*,webp*,gif*,tga*,pnm*,qoi*,ico*,icns*,pdf*
Mp4 Video 'MP4' [mp4] -> wav*,aiff*,flac*,m4a*,caf*,au*,mov*,mkv*,webm*,3gp*,3g2*,m4v*
Mov Video 'MOV' [mov] -> wav*,aiff*,flac*,m4a*,caf*,au*,mp4*,mkv*,webm*,3gp*,3g2*,m4v*
Mkv Video 'MKV' [mkv] -> wav*,aiff*,flac*,m4a*,caf*,au*,mp4*,mov*,webm*,3gp*,3g2*,m4v*
Webm Video 'WebM' [webm] -> wav*,aiff*,flac*,m4a*,caf*,au*,mp4*,mov*,mkv*,3gp*,3g2*,m4v*
ThreeGp Video '3GP' [3gp] -> wav*,aiff*,flac*,m4a*,caf*,au*,mp4*,mov*,mkv*,webm*,3g2*,m4v*
ThreeG2 Video '3G2' [3g2] -> wav*,aiff*,flac*,m4a*,caf*,au*,mp4*,mov*,mkv*,webm*,3gp*,m4v*
M4v Video 'M4V' [m4v] -> wav*,aiff*,flac*,m4a*,caf*,au*,mp4*,mov*,mkv*,webm*,3gp*,3g2*
Mpegts Video 'MPEG-TS' [ts,mts,m2ts] input-only -> wav*,aiff*,flac*,m4a*,caf*,au*,mp4*,mov*,mkv*,3gp*,3g2*,m4v*
Mpegps Video 'MPEG-PS' [mpg,mpeg,vob] input-only -> wav*,aiff*,flac*,m4a*,caf*,au*,mp4*,mov*,mkv*,3gp*,3g2*,m4v*
Srt Subtitle 'SRT' [srt] -> plain-text,vtt,ass,ssa,lrc,ttml,sbv,microdvd
Vtt Subtitle 'WebVTT' [vtt] -> plain-text,srt,ass,ssa,lrc,ttml,sbv,microdvd
Ass Subtitle 'ASS' [ass] -> plain-text,srt,vtt,ass,ssa,ttml,sbv,microdvd
Ssa Subtitle 'SSA' [ssa] -> plain-text,srt,vtt,ass,ssa,ttml,sbv,microdvd
Lrc Subtitle 'LRC' [lrc] -> plain-text,srt,vtt
Ttml Subtitle 'TTML' [ttml,dfxp] -> plain-text,srt,vtt,ass,ssa,sbv,microdvd
Sbv Subtitle 'SBV' [sbv] -> plain-text,srt,vtt,ass,ssa,ttml,microdvd
MicroDvd Subtitle 'MicroDVD' [sub] -> plain-text,srt,vtt,ass,ssa,ttml,sbv
Zip Archive 'ZIP archive' [zip] -> zip,tar,tar.gz,tar.zst,tar.xz,tar.bz2,gz,zst,xz,bz2,lz4,7z
Tar Archive 'TAR archive' [tar] -> zip,tar.gz,tar.zst,tar.xz,tar.bz2,gz,zst,xz,bz2,lz4,7z
TarGz Archive 'TAR.GZ archive' [tgz,tar.gz] -> zip,tar,tar.gz,tar.zst,tar.xz,tar.bz2,7z
TarZst Archive 'TAR.ZST archive' [tzst,tar.zst] -> zip,tar,tar.gz,tar.zst,tar.xz,tar.bz2,7z
TarXz Archive 'TAR.XZ archive' [txz,tar.xz] -> zip,tar,tar.gz,tar.zst,tar.xz,tar.bz2,7z
TarBz2 Archive 'TAR.BZ2 archive' [tbz2,tar.bz2] -> zip,tar,tar.gz,tar.zst,tar.xz,tar.bz2,7z
Gzip Archive 'GZIP file' [] compressed -> zip,tar,7z
Zstd Archive 'Zstandard file' [] compressed -> zip,tar,7z
Xz Archive 'XZ file' [] compressed -> zip,tar,7z
Bzip2 Archive 'BZIP2 file' [] compressed -> zip,tar,7z
Lz4 Archive 'LZ4 file' [lz4] -> zip,tar,7z
Cab Archive 'Windows cabinet' [cab] input-only -> zip*,tar*,tar.gz*,7z*
Iso Archive 'ISO 9660 disc image' [iso] input-only -> zip*,tar*,tar.gz*,7z*
SevenZ Archive '7Z archive' [7z] -> zip,tar,tar.gz,tar.zst,tar.xz,tar.bz2,gz,zst,xz,bz2,lz4,7z
Cbz Archive 'CBZ comic archive' [cbz] input-only -> pdf
Cb7 Archive 'CB7 comic archive' [cb7] input-only -> pdf
Ttf Font 'TrueType font' [ttf] -> woff*,woff2*
Otf Font 'OpenType font' [otf] -> woff*,woff2*
Woff Font 'WOFF font' [woff] -> ttf*,otf*,woff2*
Woff2 Font 'WOFF2 font' [woff2] -> ttf*,otf*,woff*
Eot Font 'Embedded OpenType font' [eot] input-only -> ttf*,otf*,woff*,woff2*
Ttc Font 'TrueType collection' [ttc] input-only -> ttf*,otf*,woff*,woff2*
Otc Font 'OpenType collection' [otc] input-only -> ttf*,otf*,woff*,woff2*
Stl Model 'STL model' [stl] -> obj*,ply*
Obj Model 'OBJ model' [obj] -> stl*,ply*
Ply Model 'PLY model' [ply] -> stl*,obj*
Pptx Presentation 'PowerPoint presentation' [pptx,ppsx,potx,pptm,ppsm,potm] -> png*,jpg*,pdf*
Odp Presentation 'OpenDocument presentation' [odp,fodp] input-only -> png*,jpg*,pdf*,pptx*
";

    let mut rendered = String::new();
    for input in InputFormat::ALL {
        let targets: Vec<String> = routes(input)
            .iter()
            .map(|route| match route_maturity(input, route.output) {
                Some(Maturity::Stable) => route.output.token().to_string(),
                Some(Maturity::Beta) => format!("{}*", route.output.token()),
                None => panic!("{input:?} to {:?} has no maturity", route.output),
            })
            .collect();
        let declared: Vec<OutputFormat> = routes(input).iter().map(|route| route.output).collect();
        assert_eq!(declared, allowed_outputs(input), "{input:?}");
        let flags: String = [
            (input.is_input_only(), " input-only"),
            (input.reads_compressed(), " compressed"),
            (input.is_workbook(), " workbook"),
            (input.has_sheets(), " sheets"),
        ]
        .into_iter()
        .filter_map(|(set, flag)| set.then_some(flag))
        .collect();
        rendered.push_str(&format!(
            "{input:?} {:?} '{}' [{}]{flags} -> {}\n",
            input.family(),
            input.label(),
            spellings(|ext| InputFormat::from_extension(ext) == Some(input)),
            targets.join(",")
        ));
    }

    assert_eq!(
        rendered, FROZEN,
        "the conversion matrix changed. Any change here also has to land in the frontend matrix \
         (regenerate src/formats.generated.ts via `cargo xtask gen-frontend-formats`) and every \
         other surface that reads the matrix.\n--- now ---\n{rendered}--- frozen ---\n{FROZEN}"
    );
}

#[test]
fn the_output_formats_are_unchanged() {
    const FROZEN: &str = "\
Parquet Tabular 'to Parquet' .parquet parquet [parquet]
Arrow Tabular 'to Arrow IPC' .arrow arrow [arrow,feather]
Csv Tabular 'to CSV' .csv csv [csv]
Tsv Tabular 'to TSV' .tsv tsv [tsv]
Psv Tabular 'to PSV' .psv psv [psv]
DelimitedText Tabular 'to delimited text' .txt delimited-text []
Json Tabular 'to JSON' .json json [json]
Jsonl Tabular 'to JSONL' .jsonl jsonl [jsonl,ndjson]
Msgpack Tabular 'to MessagePack' .msgpack msgpack [msgpack,mpk]
Bson Tabular 'to BSON' .bson bson [bson]
Cbor Tabular 'to CBOR' .cbor cbor [cbor]
Xlsx Tabular 'to Excel' .xlsx xlsx [xlsx,xlsm]
Ods Tabular 'to OpenDocument (ODS)' .ods ods [ods]
Geojson Tabular 'to GeoJSON' .geojson geojson [geojson]
Gpx Tabular 'to GPX' .gpx gpx [gpx]
Kml Tabular 'to KML' .kml kml [kml]
Kmz Tabular 'to KMZ' .kmz kmz [kmz]
Docx Document 'to Word (DOCX)' .docx docx [docx]
Markdown Document 'to Markdown' .md markdown [md,markdown]
PlainText Document 'to plain text' .txt plain-text []
Png Image 'to PNG' .png png [png]
Jpeg Image 'to JPEG' .jpg jpg [jpg,jpeg,jfif]
Bmp Image 'to BMP' .bmp bmp [bmp]
Tiff Image 'to TIFF' .tiff tiff [tif,tiff]
Webp Image 'to WebP' .webp webp [webp]
Gif Image 'to GIF' .gif gif [gif]
Tga Image 'to TGA' .tga tga [tga]
Pnm Image 'to PNM' .pnm pnm [pgm,ppm,pnm,pam]
Qoi Image 'to QOI' .qoi qoi [qoi]
Ico Image 'to ICO' .ico ico [ico]
Icns Image 'to ICNS' .icns icns [icns]
Pdf Document 'to PDF' .pdf pdf [pdf]
Html Document 'to HTML' .html html [html]
Epub Document 'to EPUB' .epub epub [epub]
Odt Document 'to ODT' .odt odt [odt]
Wav Audio 'to WAV' .wav wav [wav,wave]
Aiff Audio 'to AIFF' .aiff aiff [aiff,aif]
Flac Audio 'to FLAC' .flac flac [flac]
M4a Audio 'to M4A' .m4a m4a [m4a]
Caf Audio 'to CAF' .caf caf [caf]
Au Audio 'to AU' .au au [au]
Mp4 Video 'to MP4' .mp4 mp4 [mp4]
Mov Video 'to MOV' .mov mov [mov]
Mkv Video 'to MKV' .mkv mkv [mkv]
Webm Video 'to WebM' .webm webm [webm]
ThreeGp Video 'to 3GP' .3gp 3gp [3gp]
ThreeG2 Video 'to 3G2' .3g2 3g2 [3g2]
M4v Video 'to M4V' .m4v m4v [m4v]
Srt Subtitle 'to SRT' .srt srt [srt]
Vtt Subtitle 'to WebVTT' .vtt vtt [vtt]
Ass Subtitle 'to ASS' .ass ass [ass]
Ssa Subtitle 'to SSA' .ssa ssa [ssa]
Lrc Subtitle 'to LRC' .lrc lrc [lrc]
Ttml Subtitle 'to TTML' .ttml ttml [ttml,dfxp]
Sbv Subtitle 'to SBV' .sbv sbv [sbv]
MicroDvd Subtitle 'to MicroDVD' .sub microdvd [sub]
Zip Archive 'to ZIP' .zip zip [zip]
Tar Archive 'to TAR' .tar tar [tar]
TarGz Archive 'to TAR.GZ' .tar.gz tar.gz [tgz,tar.gz]
TarZst Archive 'to TAR.ZST' .tar.zst tar.zst [tzst,tar.zst]
TarXz Archive 'to TAR.XZ' .tar.xz tar.xz [txz,tar.xz]
TarBz2 Archive 'to TAR.BZ2' .tar.bz2 tar.bz2 [tbz2,tar.bz2]
Gz Archive 'to GZIP' .gz gz []
Zst Archive 'to Zstandard' .zst zst []
Xz Archive 'to XZ' .xz xz []
Bz2 Archive 'to BZIP2' .bz2 bz2 []
Lz4 Archive 'to LZ4' .lz4 lz4 []
SevenZ Archive 'to 7Z' .7z 7z [7z]
Ttf Font 'to TrueType' .ttf ttf [ttf]
Otf Font 'to OpenType' .otf otf [otf]
Woff Font 'to WOFF' .woff woff [woff]
Woff2 Font 'to WOFF2' .woff2 woff2 [woff2]
Stl Model 'to STL' .stl stl [stl]
Obj Model 'to OBJ' .obj obj [obj]
Ply Model 'to PLY' .ply ply [ply]
Pptx Presentation 'to PowerPoint (PPTX)' .pptx pptx [pptx]
";

    let rendered: String = OutputFormat::ALL
        .into_iter()
        .map(|output| {
            assert_eq!(OutputFormat::from_token(output.token()), Some(output));
            format!(
                "{output:?} {:?} '{}' .{} {} [{}]\n",
                output.family(),
                output.menu_label(),
                output.extension(),
                output.token(),
                spellings(|ext| OutputFormat::from_extension(ext) == Some(output))
            )
        })
        .collect();
    assert_eq!(rendered, FROZEN, "--- now ---\n{rendered}");
}

#[test]
fn every_spelling_resolves_the_same_in_any_case_as_a_path_and_as_a_token() {
    for ext in UNLISTED_EXTENSIONS {
        assert!(!INPUT_EXTENSIONS.contains(&ext), ".{ext}");
    }
    for ext in INPUT_EXTENSIONS.iter().chain(&UNLISTED_EXTENSIONS) {
        let upper = ext.to_uppercase();
        let input = InputFormat::from_extension(ext).expect(ext);
        assert_eq!(InputFormat::from_extension(&upper), Some(input), ".{upper}");
        let path = format!("some.file.{upper}");
        assert_eq!(InputFormat::from_path(path.as_ref()), Ok(input), "{path}");

        let output = OutputFormat::from_extension(ext);
        assert_eq!(OutputFormat::from_extension(&upper), output, ".{upper}");
        let token = OutputFormat::ALL
            .into_iter()
            .find(|output| output.token() == *ext)
            .or(output);
        for spelling in [*ext, upper.as_str()] {
            assert_eq!(OutputFormat::from_token(spelling), token, "{spelling}");
        }
    }
}
