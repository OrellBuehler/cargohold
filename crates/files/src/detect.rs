use std::io;

use miniz_oxide::inflate::decompress_to_vec_with_limit;

use crate::content::Content;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileType {
    pub extension: &'static str,
    pub mime_type: &'static str,
}

type Signature = (usize, &'static [u8], &'static str, &'static str);

const ZIP_ENTRY_LIMIT: usize = 1024 * 1024;
const NESTING_LIMIT: usize = 256;

const FIRST: &[Signature] = &[
    (0, b"BM", "bmp", "image/bmp"),
    (0, b"\x0b\x77", "ac3", "audio/vnd.dolby.dd-raw"),
    (0, b"\x78\x01", "dmg", "application/x-apple-diskimage"),
    (0, b"MZ", "exe", "application/x-msdownload"),
    (0, b"%!", "ps", "application/postscript"),
    (0, b"\x1f\xa0", "Z", "application/x-compress"),
    (0, b"\x1f\x9d", "Z", "application/x-compress"),
    (0, b"\xc7\x71", "cpio", "application/x-cpio"),
    (0, b"\x60\xea", "arj", "application/x-arj"),
    (0, b"GIF", "gif", "image/gif"),
    (0, b"II\xbc", "jxr", "image/vnd.ms-photo"),
    (0, b"\x1f\x8b\x08", "gz", "application/gzip"),
    (0, b"BZh", "bz2", "application/x-bzip2"),
    (0, b"MP+", "mpc", "audio/x-musepack"),
    (0, b"CWS", "swf", "application/x-shockwave-flash"),
    (0, b"FWS", "swf", "application/x-shockwave-flash"),
    (0, b"\xff\xd8\xff\xf7", "jls", "image/jls"),
    (0, b"\xff\xd8\xff", "jpg", "image/jpeg"),
    (0, b"Obj\x01", "avro", "application/avro"),
    (0, b"FLIF", "flif", "image/flif"),
    (0, b"8BPS", "psd", "image/vnd.adobe.photoshop"),
    (0, b"MPCK", "mpc", "audio/x-musepack"),
    (0, b"FORM", "aif", "audio/aiff"),
    (0, b"icns", "icns", "image/icns"),
    (0, b"PK\x03\x06", "zip", "application/zip"),
    (0, b"PK\x03\x08", "zip", "application/zip"),
    (0, b"PK\x05\x04", "zip", "application/zip"),
    (0, b"PK\x05\x06", "zip", "application/zip"),
    (0, b"PK\x05\x08", "zip", "application/zip"),
    (0, b"PK\x07\x04", "zip", "application/zip"),
    (0, b"PK\x07\x06", "zip", "application/zip"),
    (0, b"PK\x07\x08", "zip", "application/zip"),
    (0, b"MThd", "mid", "audio/midi"),
    (0, b"wOFF\x00\x01\x00\x00", "woff", "font/woff"),
    (0, b"wOFFOTTO", "woff", "font/woff"),
    (0, b"wOF2\x00\x01\x00\x00", "woff2", "font/woff2"),
    (0, b"wOF2OTTO", "woff2", "font/woff2"),
    (
        0,
        b"\xd4\xc3\xb2\xa1",
        "pcap",
        "application/vnd.tcpdump.pcap",
    ),
    (
        0,
        b"\xa1\xb2\xc3\xd4",
        "pcap",
        "application/vnd.tcpdump.pcap",
    ),
    (0, b"DSD ", "dsf", "audio/x-dsf"),
    (0, b"LZIP", "lz", "application/lzip"),
    (0, b"fLaC", "flac", "audio/flac"),
    (0, b"BPG\xfb", "bpg", "image/bpg"),
    (0, b"wvpk", "wv", "audio/wavpack"),
    (0, b"%PDF", "pdf", "application/pdf"),
    (0, b"\x00asm", "wasm", "application/wasm"),
];

const SECOND: &[Signature] = &[
    (0, b"MAC ", "ape", "audio/ape"),
    (0, b"SQLi", "sqlite", "application/x-sqlite3"),
    (0, b"NES\x1a", "nes", "application/x-nintendo-nes-rom"),
    (0, b"Cr24", "crx", "application/x-google-chrome-extension"),
    (0, b"MSCF", "cab", "application/vnd.ms-cab-compressed"),
    (0, b"ISc(", "cab", "application/vnd.ms-cab-compressed"),
    (0, b"\xed\xab\xee\xdb", "rpm", "application/x-rpm"),
    (0, b"\xc5\xd0\xd3\xc6", "eps", "application/eps"),
    (0, b"\x28\xb5\x2f\xfd", "zst", "application/zstd"),
    (0, b"\x7fELF", "elf", "application/x-elf"),
    (0, b"!BDN", "pst", "application/vnd.ms-outlook"),
    (0, b"PAR1", "parquet", "application/vnd.apache.parquet"),
    (0, b"PARE", "parquet", "application/vnd.apache.parquet"),
    (0, b"ttcf", "ttc", "font/collection"),
    (0, b"\xfe\xed\xfa\xce", "macho", "application/x-mach-binary"),
    (0, b"\xfe\xed\xfa\xcf", "macho", "application/x-mach-binary"),
    (0, b"\xce\xfa\xed\xfe", "macho", "application/x-mach-binary"),
    (0, b"\xcf\xfa\xed\xfe", "macho", "application/x-mach-binary"),
    (0, b"\x04\x22\x4d\x18", "lz4", "application/x-lz4"),
    (0, b"regf", "dat", "application/x-ft-windows-registry-hive"),
    (0, b"$FL2", "sav", "application/x-spss-sav"),
    (0, b"$FL3", "sav", "application/x-spss-sav"),
    (0, b"OTTO\x00", "otf", "font/otf"),
    (0, b"#!AMR", "amr", "audio/amr"),
    (0, b"{\\rtf", "rtf", "application/rtf"),
    (0, b"FLV\x01", "flv", "video/x-flv"),
    (0, b"IMPM", "it", "audio/x-it"),
    (2, b"-lh0-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lh1-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lh2-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lh3-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lh4-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lh5-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lh6-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lh7-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lzs-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lz4-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lz5-", "lzh", "application/x-lzh-compressed"),
    (2, b"-lhd-", "lzh", "application/x-lzh-compressed"),
    (0, b"ITSF", "chm", "application/vnd.ms-htmlhelp"),
    (0, b".RMF", "rm", "application/vnd.rn-realmedia"),
    (0, b"DRACO", "drc", "application/x-ft-draco"),
    (0, b"\xfd7zXZ\x00", "xz", "application/x-xz"),
    (0, b"<?xml ", "xml", "application/xml"),
    (
        0,
        b"7z\xbc\xaf\x27\x1c",
        "7z",
        "application/x-7z-compressed",
    ),
    (
        0,
        b"Rar!\x1a\x07\x00",
        "rar",
        "application/x-rar-compressed",
    ),
    (
        0,
        b"Rar!\x1a\x07\x01",
        "rar",
        "application/x-rar-compressed",
    ),
    (0, b"solid ", "stl", "model/stl"),
    (0, b"070707", "cpio", "application/x-cpio"),
    (0, b"BLENDER", "blend", "application/x-blender"),
    (0, b"!<arch>\ndebian-binary", "deb", "application/x-deb"),
    (0, b"!<arch>", "ar", "application/x-unix-archive"),
    (0, b"WEBVTT\n", "vtt", "text/vtt"),
    (0, b"WEBVTT\r", "vtt", "text/vtt"),
    (0, b"WEBVTT\t", "vtt", "text/vtt"),
    (0, b"WEBVTT ", "vtt", "text/vtt"),
    (0, b"WEBVTT\0", "vtt", "text/vtt"),
    (
        0,
        b"ARROW1\0\0",
        "arrow",
        "application/vnd.apache.arrow.file",
    ),
    (0, b"glTF\x02\0\0\0", "glb", "model/gltf-binary"),
    (4, b"free", "mov", "video/quicktime"),
    (4, b"mdat", "mov", "video/quicktime"),
    (4, b"moov", "mov", "video/quicktime"),
    (4, b"wide", "mov", "video/quicktime"),
    (0, b"IIRO\x08\0\0\0\x18", "orf", "image/x-olympus-orf"),
    (0, b"gimp xcf ", "xcf", "image/x-xcf"),
];

const THIRD: &[Signature] = &[
    (0, b"REGEDIT4\r\n", "reg", "application/x-ms-regedit"),
    (
        0,
        b"IIU\0\x18\0\0\0\x88\xe7\x74\xd8",
        "rw2",
        "image/x-panasonic-rw2",
    ),
    (0, b"\xabKTX 11\xbb\r\n\x1a\n", "ktx", "image/ktx"),
    (
        2,
        b"\x27\x0a\0\0\0\0\0\0\0\0\0\0",
        "shp",
        "application/x-esri-shape",
    ),
    (0, b"\xff\x4f\xff\x51", "j2c", "image/j2c"),
    (0, b"\xff\x0a", "jxl", "image/jxl"),
    (0, b"\0\0\0\x0cJXL \r\n\x87\n", "jxl", "image/jxl"),
];

const FOURTH: &[Signature] = &[
    (
        0,
        b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1",
        "cfb",
        "application/x-cfb",
    ),
    (36, b"acsp", "icc", "application/vnd.iccprofile"),
    (0, b"BEGIN:VCARD", "vcf", "text/vcard"),
    (0, b"BEGIN:VCALENDAR", "ics", "text/calendar"),
    (0, b"FUJIFILMCCD-RAW", "raf", "image/x-fujifilm-raf"),
    (0, b"Extended Module:", "xm", "audio/x-xm"),
    (0, b"Creative Voice File", "voc", "audio/x-voc"),
    (
        0,
        b"\x06\x0e\x2b\x34\x02\x05\x01\x01\x0d\x01\x02\x01\x01\x02",
        "mxf",
        "application/mxf",
    ),
    (44, b"SCRM", "s3m", "audio/x-s3m"),
];

const FIFTH: &[Signature] = &[
    (60, b"BOOKMOBI", "mobi", "application/x-mobipocket-ebook"),
    (128, b"DICM", "dcm", "application/dicom"),
    (
        0,
        b"L\0\0\0\x01\x14\x02\0\0\0\0\0\xc0\0\0\0\0\0\0F",
        "lnk",
        "application/x-ms-shortcut",
    ),
    (
        0,
        b"book\0\0\0\0mark\0\0\0\0",
        "alias",
        "application/x-ft-apple.alias",
    ),
    (0, b"Kaydara FBX Binary  \0", "fbx", "application/x-ft-fbx"),
    (
        0,
        b"\x06\x06\xed\xf5\xd8\x1d\x46\xe5\xbd\x31\xef\xe7\xfe\x74\xb7\x1d",
        "indd",
        "application/x-indesign",
    ),
    (
        0,
        b"\xff\xff\0\0\x07\0\0\0\x04\0\0\0\x01\0\x01\0",
        "jmp",
        "application/x-jmp-data",
    ),
    (
        0,
        b"\0\0\xff\xff\0\0\0\x07\0\0\0\x04\0\x01\0\x01",
        "jmp",
        "application/x-jmp-data",
    ),
];

const LAST: &[Signature] = &[
    (
        0,
        b"-----BEGIN PGP MESSAGE-----",
        "pgp",
        "application/pgp-encrypted",
    ),
    (0, b"\0\0\x01\xba", "mpg", "video/mpeg"),
    (0, b"\0\0\x01\xb3", "mpg", "video/mpeg"),
    (0, b"\0\x01\0\0\0", "ttf", "font/ttf"),
    (0, b"\0\0\x01\0", "ico", "image/x-icon"),
    (0, b"\0\0\x02\0", "cur", "image/x-icon"),
];

fn found(extension: &'static str, mime_type: &'static str) -> Option<FileType> {
    Some(FileType {
        extension,
        mime_type,
    })
}

struct Reader<'a> {
    content: &'a Content,
    start: u64,
    head: [u8; 512],
}

pub fn detect(content: &Content) -> io::Result<Option<FileType>> {
    if content.size() < 2 {
        return Ok(None);
    }
    let mut start = 0;
    for _ in 0..NESTING_LIMIT {
        let mut head = [0; 512];
        let read = content.read(start, head.len())?;
        head[..read.len()].copy_from_slice(&read);
        let reader = Reader {
            content,
            start,
            head,
        };
        if reader.is(0, b"\xef\xbb\xbf") {
            start += 3;
            continue;
        }
        if reader.is(0, b"ID3") {
            let size = head[6..10]
                .iter()
                .fold(0, |size, byte| size << 7 | u64::from(byte & 0x7f));
            if read.len() < 10 {
                return Ok(None);
            }
            start += 10 + size;
            if start > content.size() {
                return Ok(found("mp3", "audio/mpeg"));
            }
            continue;
        }
        return reader.detect();
    }
    Ok(None)
}

impl Reader<'_> {
    fn is(&self, offset: usize, bytes: &[u8]) -> bool {
        self.head[offset..].starts_with(bytes)
    }

    fn at(&self, offset: u64, length: usize) -> io::Result<std::borrow::Cow<'_, [u8]>> {
        self.content.read(self.start + offset, length)
    }

    fn size(&self) -> u64 {
        self.content.size() - self.start
    }

    fn look_up(&self, signatures: &[Signature]) -> Option<FileType> {
        let (_, _, extension, mime_type) = signatures
            .iter()
            .find(|(offset, bytes, ..)| self.is(*offset, bytes))?;
        found(extension, mime_type)
    }

    fn detect(&self) -> io::Result<Option<FileType>> {
        if self.is(0, b"%!PS-Adobe-") && self.is(14, b" EPSF-") {
            return Ok(found("eps", "application/eps"));
        }
        if self.is(0, b"PK\x03\x04") {
            return Ok(Some(self.zip()?));
        }
        if self.is(0, b"!<arch>") && self.size() < 21 {
            return Ok(None);
        }
        if self.is(0, b"OggS") {
            return Ok(self.ogg());
        }
        if let Some(file_type) = self.look_up(FIRST) {
            return Ok(Some(file_type));
        }
        for (mark, is_big_endian) in [(b"II", false), (b"MM", true)] {
            if self.is(0, mark) {
                match self.tiff(is_big_endian)? {
                    Tiff::Found(file_type) => return Ok(Some(file_type)),
                    Tiff::Broken => return Ok(None),
                    Tiff::Other => {}
                }
            }
        }
        if self.is(0, b"\x1a\x45\xdf\xa3") {
            return self.ebml();
        }
        if let Some(file_type) = self.mpeg_program().or_else(|| self.cafebabe()) {
            return Ok(Some(file_type));
        }
        if self.is(0, b"AC")
            && self.head[2..6].iter().all(u8::is_ascii_digit)
            && (b"1000"..=b"1050").contains(&&[
                self.head[2],
                self.head[3],
                self.head[4],
                self.head[5],
            ])
        {
            return Ok(found("dwg", "image/vnd.dwg"));
        }
        if self.is(0, b"\x89PNG\r\n\x1a\n") {
            return self.png();
        }
        if let Some(file_type) = self.look_up(SECOND) {
            return Ok(Some(file_type));
        }
        if self.is(4, b"ftyp") && self.head[8] & 0x60 != 0 {
            return Ok(self.iso_media());
        }
        if let Some(file_type) = self.riff().or_else(|| self.look_up(THIRD)) {
            return Ok(Some(file_type));
        }
        if self.is(0, b"\x30\x26\xb2\x75\x8e\x66\xcf\x11\xa6\xd9") {
            return self.asf();
        }
        if (self.is(0, b"\x7e\x10\x04") || self.is(0, b"\x7e\x18\x04")) && self.is(4, b"0MIE") {
            return Ok(found("mie", "application/x-mie"));
        }
        if self.is(0, b"\0\0\0\x0cjP  \r\n\x87\n") {
            return Ok(match &self.head[20..24] {
                b"jp2 " => found("jp2", "image/jp2"),
                b"jpx " => found("jpx", "image/jpx"),
                b"jpm " => found("jpm", "image/jpm"),
                b"mjp2" => found("mj2", "image/mj2"),
                _ => None,
            });
        }
        if self.is(0, b"\xfe\xff") {
            let is_xml = self.is(2, b"\0<\0?\0x\0m\0l\0 ");
            return Ok(is_xml.then(|| found("xml", "application/xml")).flatten());
        }
        if self.is(7, b"**ACE") && self.is(12, b"**") {
            return Ok(found("ace", "application/x-ace-compressed"));
        }
        if let Some(file_type) = self.look_up(FOURTH) {
            return Ok(Some(file_type));
        }
        if self.is_asar() {
            return Ok(found("asar", "application/x-asar"));
        }
        let packets = |offset: usize| self.head[offset] == 0x47 && self.head[offset + 188] == 0x47;
        if packets(0) || packets(4) || (self.head[4] == 0x47 && self.head[196] == 0x47) {
            return Ok(found("mts", "video/mp2t"));
        }
        if self.is(34, b"LP")
            && [b"\0\0\x01", b"\x01\0\x02", b"\x02\0\x02"]
                .iter()
                .any(|version| self.is(8, *version))
        {
            return Ok(found("eot", "application/vnd.ms-fontobject"));
        }
        if let Some(file_type) = self.look_up(FIFTH) {
            return Ok(Some(file_type));
        }
        if self.is_tar() {
            return Ok(found("tar", "application/x-tar"));
        }
        if self.is(0, b"\xff\xfe")
            && let Some(file_type) = self.little_endian_text()
        {
            return Ok(Some(file_type));
        }
        Ok(self.look_up(LAST).or_else(|| self.mpeg_audio()))
    }

    fn ogg(&self) -> Option<FileType> {
        if self.size() < 36 {
            return None;
        }
        for (bytes, extension, mime_type) in [
            (&b"OpusHead"[..], "opus", "audio/ogg; codecs=opus"),
            (b"\x80theora", "ogv", "video/ogg"),
            (b"\x01video\0", "ogm", "video/ogg"),
            (b"\x7fFLAC", "oga", "audio/ogg"),
            (b"Speex  ", "spx", "audio/ogg"),
            (b"\x01vorbis", "ogg", "audio/ogg"),
        ] {
            if self.is(28, bytes) {
                return found(extension, mime_type);
            }
        }
        found("ogx", "application/ogg")
    }

    fn mpeg_program(&self) -> Option<FileType> {
        if !self.is(0, b"\0\0\x01\xba") {
            return None;
        }
        if self.head[4] & 0xf1 == 0x21 {
            return found("mpg", "video/MP1S");
        }
        (self.head[4] & 0xc4 == 0x44)
            .then(|| found("mpg", "video/MP2P"))
            .flatten()
    }

    fn cafebabe(&self) -> Option<FileType> {
        if !self.is(0, b"\xca\xfe\xba\xbe") {
            return None;
        }
        let architectures = number(&self.head[4..8], true);
        if (1..=30).contains(&architectures) {
            return found("macho", "application/x-mach-binary");
        }
        (number(&self.head[6..8], true) > 30)
            .then(|| found("class", "application/java-vm"))
            .flatten()
    }

    fn riff(&self) -> Option<FileType> {
        if !self.is(0, b"RIFF") {
            return None;
        }
        for (bytes, extension, mime_type) in [
            (&b"WEBP"[..], "webp", "image/webp"),
            (b"AVI", "avi", "video/vnd.avi"),
            (b"WAVE", "wav", "audio/wav"),
            (b"QLCM", "qcp", "audio/qcelp"),
        ] {
            if self.is(8, bytes) {
                return found(extension, mime_type);
            }
        }
        None
    }

    fn iso_media(&self) -> Option<FileType> {
        let brand: String = self.head[8..12].iter().copied().map(char::from).collect();
        let brand = brand.replacen('\0', " ", 1);
        match brand.trim() {
            "avif" | "avis" => found("avif", "image/avif"),
            "mif1" => found("heic", "image/heif"),
            "msf1" => found("heic", "image/heif-sequence"),
            "heic" | "heix" => found("heic", "image/heic"),
            "hevc" | "hevx" => found("heic", "image/heic-sequence"),
            "qt" => found("mov", "video/quicktime"),
            "M4V" | "M4VH" | "M4VP" => found("m4v", "video/x-m4v"),
            "M4P" => found("m4p", "video/mp4"),
            "M4B" => found("m4b", "audio/mp4"),
            "M4A" => found("m4a", "audio/x-m4a"),
            "F4V" => found("f4v", "video/mp4"),
            "F4P" => found("f4p", "video/mp4"),
            "F4A" => found("f4a", "audio/mp4"),
            "F4B" => found("f4b", "audio/mp4"),
            "crx" => found("cr3", "image/x-canon-cr3"),
            brand if brand.starts_with("3g2") => found("3g2", "video/3gpp2"),
            brand if brand.starts_with("3g") => found("3gp", "video/3gpp"),
            _ => found("mp4", "video/mp4"),
        }
    }

    fn png(&self) -> io::Result<Option<FileType>> {
        let mut position = 8;
        let mut has_header = false;
        for _ in 0..512 {
            let chunk = self.at(position, 8)?;
            if chunk.len() < 8 {
                return Ok(None);
            }
            let length = number(&chunk[..4], true);
            if length > i32::MAX as u64 {
                return Ok(None);
            }
            match &chunk[4..] {
                b"IDAT" => break,
                b"acTL" => return Ok(found("apng", "image/apng")),
                b"IHDR" if length != 13 => return Ok(None),
                b"IHDR" => has_header = true,
                b"CgBI" => {}
                _ if !has_header => return Ok(None),
                _ => {}
            }
            position += 12 + length;
            if position + 8 >= self.size() {
                break;
            }
        }
        Ok(found("png", "image/png"))
    }

    fn tiff(&self, is_big_endian: bool) -> io::Result<Tiff> {
        let tiff = Tiff::Found(FileType {
            extension: "tif",
            mime_type: "image/tiff",
        });
        let at = |offset: usize, length: usize| {
            number(&self.head[offset..offset + length], is_big_endian)
        };
        match at(2, 2) {
            43 => return Ok(tiff),
            42 => {}
            _ => return Ok(Tiff::Other),
        }
        let offset = at(4, 4);
        let raw = |extension, mime_type| {
            Ok(Tiff::Found(FileType {
                extension,
                mime_type,
            }))
        };
        if offset >= 6 && self.is(8, b"CR") {
            return raw("cr2", "image/x-canon-cr2");
        }
        if offset >= 8 && [(0x1c, 0xfe), (0x1f, 0x0b)].contains(&(at(8, 2), at(10, 2))) {
            return raw("nef", "image/x-nikon-nef");
        }
        let tags = self.at(offset, 2)?;
        if tags.len() < 2 {
            return Ok(Tiff::Broken);
        }
        let tags = number(&tags, is_big_endian) as usize;
        if tags > 512 {
            return Ok(tiff);
        }
        let entries = self.at(offset + 2, tags * 12)?;
        for entry in entries.as_chunks::<12>().0 {
            match number(&entry[..2], is_big_endian) {
                50_341 => return raw("arw", "image/x-sony-arw"),
                50_706 => return raw("dng", "image/x-adobe-dng"),
                _ => {}
            }
        }
        if entries.len() < tags * 12 {
            return Ok(Tiff::Broken);
        }
        Ok(tiff)
    }

    fn ebml(&self) -> io::Result<Option<FileType>> {
        let element = |position: &mut u64| -> io::Result<Option<(u64, u64)>> {
            let mut values = [0; 2];
            for (index, value) in values.iter_mut().enumerate() {
                let bytes = self.at(*position, 9)?;
                let Some(length) = bytes.first().map(|byte| byte.leading_zeros() as usize + 1)
                else {
                    return Ok(None);
                };
                let Some(field) = bytes.get(..length) else {
                    return Ok(None);
                };
                *value = number(field, true);
                if index == 1 && length < 9 {
                    *value ^= 1 << (7 * length);
                }
                *position += length as u64;
            }
            Ok(Some((values[0], values[1])))
        };
        let mut position = 0;
        if element(&mut position)?.is_none() {
            return Ok(None);
        }
        for _ in 0..256 {
            let Some((id, length)) = element(&mut position)? else {
                return Ok(None);
            };
            if id == 0x4282 {
                let kind = self.at(position, length.min(64) as usize)?;
                let kind = kind.split(|byte| *byte == 0).next().unwrap_or_default();
                return Ok(match kind {
                    _ if length > 64 => None,
                    b"webm" => found("webm", "video/webm"),
                    b"matroska" => found("mkv", "video/matroska"),
                    _ => None,
                });
            }
            position = position.saturating_add(length);
            if position >= self.size() {
                return Ok(None);
            }
        }
        Ok(None)
    }

    fn asf(&self) -> io::Result<Option<FileType>> {
        let mut position = 30;
        for _ in 0..512 {
            let header = self.at(position, 40)?;
            if header.len() < 40 {
                break;
            }
            let size = number(&header[16..24], false);
            if size < 24 {
                return Ok(None);
            }
            if header
                .starts_with(b"\x91\x07\xdc\xb7\xb7\xa9\xcf\x11\x8e\xe6\x00\xc0\x0c\x20\x53\x65")
            {
                let kind = &header[24..40];
                if kind == b"\x40\x9e\x69\xf8\x4d\x5b\xcf\x11\xa8\xfd\x00\x80\x5f\x5c\x44\x2b" {
                    return Ok(found("asf", "audio/x-ms-asf"));
                }
                if kind == b"\xc0\xef\x19\xbc\x4d\x5b\xcf\x11\xa8\xfd\x00\x80\x5f\x5c\x44\x2b" {
                    return Ok(found("asf", "video/x-ms-asf"));
                }
                break;
            }
            position = position.saturating_add(size);
            if position >= self.size() {
                break;
            }
        }
        Ok(found("asf", "application/vnd.ms-asf"))
    }

    fn is_asar(&self) -> bool {
        if !self.is(0, b"\x04\0\0\0") {
            return false;
        }
        let size = number(&self.head[12..16], false) as usize;
        let header = self.head.get(16..16 + size).filter(|_| size > 12);
        header
            .and_then(|header| serde_json::from_slice::<serde_json::Value>(header).ok())
            .is_some_and(|header| header.get("files").is_some_and(|files| !files.is_null()))
    }

    fn is_tar(&self) -> bool {
        if self.is(257, b"ustar") && [0, b' '].contains(&self.head[262]) {
            return true;
        }
        if !self.is(257, b"\0\0\0\0\0\0") {
            return false;
        }
        let sum = self.head[148..154].split(|byte| *byte == 0).next();
        let sum = sum.and_then(|sum| std::str::from_utf8(sum).ok());
        let digits: String = sum
            .unwrap_or_default()
            .trim()
            .chars()
            .take_while(|char| ('0'..='7').contains(char))
            .collect();
        let real: u64 = self.head[..148]
            .iter()
            .chain(&self.head[156..])
            .map(|byte| u64::from(*byte))
            .sum();
        u64::from_str_radix(&digits, 8).is_ok_and(|sum| sum == real + 8 * 0x20)
    }

    fn little_endian_text(&self) -> Option<FileType> {
        let is = |offset: usize, text: &str| {
            let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
            self.is(offset, &bytes)
        };
        if is(2, "<?xml ") {
            return found("xml", "application/xml");
        }
        if self.is(2, b"\xff\x0e") && is(4, "SketchUp Model") {
            return found("skp", "application/vnd.sketchup.skp");
        }
        is(2, "Windows Registry Editor Version 5.00\r\n")
            .then(|| found("reg", "application/x-ms-regedit"))
            .flatten()
    }

    fn mpeg_audio(&self) -> Option<FileType> {
        let flags = self.head[1];
        if self.head[0] != 0xff || flags & 0xe0 != 0xe0 {
            return None;
        }
        if flags & 0x16 == 0x10 {
            return found("aac", "audio/aac");
        }
        match flags & 0x06 {
            0x02 => found("mp3", "audio/mpeg"),
            0x04 => found("mp2", "audio/mpeg"),
            0x06 => found("mp1", "audio/mpeg"),
            _ => None,
        }
    }

    fn zip(&self) -> io::Result<FileType> {
        let mut seen = ZipEntries::default();
        let mut position = 0;
        let mut scanned = 0;
        let mut is_cut_off = false;
        for _ in 0..1024 {
            let header = self.at(position, 30)?;
            if header.len() < 30 || !header.starts_with(b"PK\x03\x04") {
                is_cut_off = header.len() < 30 && !header.starts_with(b"PK\x01\x02");
                break;
            }
            let has_descriptor = header[6] & 8 != 0;
            let method = number(&header[8..10], false);
            let mut size = number(&header[18..22], false);
            let full_size = number(&header[22..26], false);
            let name_length = number(&header[26..28], false) as usize;
            let extra_length = number(&header[28..30], false);
            let name = self.at(position + 30, name_length)?;
            let name = String::from_utf8_lossy(&name).into_owned();
            let start = position + 30 + name_length as u64 + extra_length;
            if let Some(file_type) = seen.add(&name) {
                return Ok(file_type);
            }
            let is_small = size.max(full_size) <= ZIP_ENTRY_LIMIT as u64;
            let is_types = name == "[Content_Types].xml";
            seen.content_types |= is_types;
            let is_readable = is_small && (is_types || name == "mimetype");
            seen.is_unreadable |= is_types && !is_small;
            if has_descriptor && size == 0 {
                let limit = ZIP_ENTRY_LIMIT.saturating_sub(scanned);
                let data = self.at(start, limit)?;
                let Some(found) = find_descriptor(&data) else {
                    is_cut_off = true;
                    seen.is_unreadable |= is_types;
                    break;
                };
                scanned += found;
                size = found as u64;
            }
            if is_readable {
                let data = self.at(start, size as usize)?;
                let text = match method {
                    0 => Some(data.into_owned()),
                    8 => decompress_to_vec_with_limit(&data, ZIP_ENTRY_LIMIT).ok(),
                    _ => None,
                };
                let Some(text) = text else {
                    seen.is_unreadable |= is_types;
                    break;
                };
                let text = String::from_utf8_lossy(&text);
                let kind = match is_types {
                    true => main_content_type(&text),
                    false => Some(text.trim()),
                };
                seen.is_unreadable |= is_types;
                if let Some(file_type) = kind.and_then(office_type) {
                    return Ok(file_type);
                }
                break;
            }
            position = start + size + if has_descriptor { 16 } else { 0 };
        }
        let by_folder = if seen.content_types {
            seen.folder_type().filter(|_| !seen.is_unreadable)
        } else {
            seen.folder_type().filter(|_| is_cut_off)
        };
        Ok(by_folder.or_else(|| seen.apple_type()).unwrap_or(FileType {
            extension: "zip",
            mime_type: "application/zip",
        }))
    }
}

enum Tiff {
    Found(FileType),
    Broken,
    Other,
}

fn number(bytes: &[u8], is_big_endian: bool) -> u64 {
    let add = |value: u64, byte: &u8| value << 8 | u64::from(*byte);
    if is_big_endian {
        bytes.iter().fold(0, add)
    } else {
        bytes.iter().rev().fold(0, add)
    }
}

fn find_descriptor(data: &[u8]) -> Option<usize> {
    data.windows(16).enumerate().find_map(|(index, window)| {
        let is_found =
            window.starts_with(b"PK\x07\x08") && number(&window[8..12], false) as usize == index;
        is_found.then_some(index)
    })
}

#[derive(Default)]
struct ZipEntries {
    content_types: bool,
    is_unreadable: bool,
    word: bool,
    slides: bool,
    sheets: bool,
    model: bool,
    apple_document: bool,
    apple_slides: bool,
    apple_tables: bool,
}

impl ZipEntries {
    fn add(&mut self, name: &str) -> Option<FileType> {
        self.word |= name.starts_with("word/");
        self.slides |= name.starts_with("ppt/");
        self.sheets |= name.starts_with("xl/");
        self.model |= name.starts_with("3D/") && name.ends_with(".model");
        self.apple_document |= name == "Index/Document.iwa";
        self.apple_slides |= name.starts_with("Index/MasterSlide");
        self.apple_tables |= name.starts_with("Index/Tables/");
        if (self.apple_slides || self.apple_tables)
            && let Some(file_type) = self.apple_type()
        {
            return Some(file_type);
        }
        if self.content_types
            && !self.is_unreadable
            && name != "[Content_Types].xml"
            && let Some(file_type) = self.folder_type()
        {
            return Some(file_type);
        }
        match name {
            "META-INF/mozilla.rsa" => return found("xpi", "application/x-xpinstall"),
            "META-INF/MANIFEST.MF" => return found("jar", "application/java-archive"),
            _ => {}
        }
        let is_code = name.match_indices("classes").any(|(index, _)| {
            name[index + 7..]
                .trim_start_matches(|char: char| char.is_ascii_digit())
                .starts_with(".dex")
        });
        is_code
            .then(|| found("apk", "application/vnd.android.package-archive"))
            .flatten()
    }

    fn folder_type(&self) -> Option<FileType> {
        if self.word {
            office_type("application/vnd.openxmlformats-officedocument.wordprocessingml.document")
        } else if self.slides {
            office_type("application/vnd.openxmlformats-officedocument.presentationml.presentation")
        } else if self.sheets {
            office_type("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
        } else if self.model {
            found("3mf", "model/3mf")
        } else {
            None
        }
    }

    fn apple_type(&self) -> Option<FileType> {
        if !self.apple_document {
            None
        } else if self.apple_slides {
            found("key", "application/vnd.apple.keynote")
        } else if self.apple_tables {
            found("numbers", "application/vnd.apple.numbers")
        } else {
            found("pages", "application/vnd.apple.pages")
        }
    }
}

fn main_content_type(xml: &str) -> Option<&str> {
    const MODEL: &str = "application/vnd.ms-package.3dmanufacturing-3dmodel+xml";
    match xml.find(".main+xml\"") {
        Some(end) => xml[..end].rsplit('"').next(),
        None => xml
            .contains(&format!("ContentType=\"{MODEL}\""))
            .then_some(MODEL),
    }
}

const OFFICE: &[(&str, &str, &str)] = &[
    ("application/epub+zip", "epub", ""),
    ("application/vnd.oasis.opendocument.text", "odt", ""),
    (
        "application/vnd.oasis.opendocument.text-template",
        "ott",
        "",
    ),
    ("application/vnd.oasis.opendocument.spreadsheet", "ods", ""),
    (
        "application/vnd.oasis.opendocument.spreadsheet-template",
        "ots",
        "",
    ),
    ("application/vnd.oasis.opendocument.presentation", "odp", ""),
    (
        "application/vnd.oasis.opendocument.presentation-template",
        "otp",
        "",
    ),
    ("application/vnd.oasis.opendocument.graphics", "odg", ""),
    (
        "application/vnd.oasis.opendocument.graphics-template",
        "otg",
        "",
    ),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.slideshow",
        "ppsx",
        "",
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xlsx",
        "",
    ),
    (
        "application/vnd.ms-excel.sheet.macroenabled",
        "xlsm",
        "application/vnd.ms-excel.sheet.macroenabled.12",
    ),
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.template",
        "xltx",
        "",
    ),
    (
        "application/vnd.ms-excel.template.macroenabled",
        "xltm",
        "application/vnd.ms-excel.template.macroenabled.12",
    ),
    (
        "application/vnd.ms-powerpoint.slideshow.macroenabled",
        "ppsm",
        "application/vnd.ms-powerpoint.slideshow.macroenabled.12",
    ),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "docx",
        "",
    ),
    (
        "application/vnd.ms-word.document.macroenabled",
        "docm",
        "application/vnd.ms-word.document.macroenabled.12",
    ),
    (
        "application/vnd.openxmlformats-officedocument.wordprocessingml.template",
        "dotx",
        "",
    ),
    (
        "application/vnd.ms-word.template.macroenabledtemplate",
        "dotm",
        "application/vnd.ms-word.template.macroenabled.12",
    ),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.template",
        "potx",
        "",
    ),
    (
        "application/vnd.ms-powerpoint.template.macroenabled",
        "potm",
        "application/vnd.ms-powerpoint.template.macroenabled.12",
    ),
    (
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "pptx",
        "",
    ),
    (
        "application/vnd.ms-powerpoint.presentation.macroenabled",
        "pptm",
        "application/vnd.ms-powerpoint.presentation.macroenabled.12",
    ),
    (
        "application/vnd.ms-visio.drawing",
        "vsdx",
        "application/vnd.visio",
    ),
    (
        "application/vnd.ms-package.3dmanufacturing-3dmodel+xml",
        "3mf",
        "model/3mf",
    ),
];

fn office_type(mime_type: &str) -> Option<FileType> {
    let mime_type = mime_type.to_lowercase();
    let (name, extension, own) = OFFICE.iter().find(|(name, ..)| *name == mime_type)?;
    found(extension, if own.is_empty() { name } else { own })
}
