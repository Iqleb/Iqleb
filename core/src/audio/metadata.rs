use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagField {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Track,
    Disc,
    Year,
    Genre,
    Comment,
    Cover,
}

impl TagField {
    pub const ALL: [TagField; 10] = [
        Self::Title,
        Self::Artist,
        Self::Album,
        Self::AlbumArtist,
        Self::Track,
        Self::Disc,
        Self::Year,
        Self::Genre,
        Self::Comment,
        Self::Cover,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::AlbumArtist => "album artist",
            Self::Track => "track",
            Self::Disc => "disc",
            Self::Year => "year",
            Self::Genre => "genre",
            Self::Comment => "comment",
            Self::Cover => "cover art",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagContainer {
    Id3v2,
    VorbisComment,
    Mp4Ilst,
    Aiff,
    Riff,
    Au,
    Caf,
    Untagged,
}

impl TagContainer {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Id3v2 => "ID3v2 tags",
            Self::VorbisComment => "Vorbis comments",
            Self::Mp4Ilst => "MP4 tags",
            Self::Aiff => "AIFF chunks",
            Self::Riff => "RIFF INFO chunks",
            Self::Au => "the AU annotation field",
            Self::Caf => "the CAF info chunk",
            Self::Untagged => "an untagged container",
        }
    }

    pub const fn holds(self, field: TagField) -> bool {
        match self {
            Self::Id3v2 | Self::VorbisComment | Self::Mp4Ilst => true,
            Self::Aiff => matches!(
                field,
                TagField::Title | TagField::Artist | TagField::Comment
            ),
            Self::Riff | Self::Au | Self::Caf => !matches!(
                field,
                TagField::AlbumArtist | TagField::Disc | TagField::Cover
            ),
            Self::Untagged => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberOf {
    pub number: u32,
    pub total: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverArt {
    pub mime: String,
    pub data: Vec<u8>,
}

impl CoverArt {
    pub(super) fn mp4_class(&self) -> Option<u32> {
        const JPEG: u32 = 13;
        const PNG: u32 = 14;
        const BMP: u32 = 27;
        if self.data.starts_with(b"\xFF\xD8\xFF") {
            return Some(JPEG);
        }
        if self.data.starts_with(b"\x89PNG\r\n\x1A\n") {
            return Some(PNG);
        }
        match self.mime.to_ascii_lowercase().as_str() {
            "image/jpeg" | "image/jpg" => Some(JPEG),
            "image/png" => Some(PNG),
            "image/bmp" => Some(BMP),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioTags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track: Option<NumberOf>,
    pub disc: Option<NumberOf>,
    pub year: Option<u16>,
    pub genre: Option<String>,
    pub comment: Option<String>,
    pub cover: Option<CoverArt>,
}

impl AudioTags {
    pub(super) fn fill_from(&mut self, other: AudioTags) {
        self.title = self.title.take().or(other.title);
        self.artist = self.artist.take().or(other.artist);
        self.album = self.album.take().or(other.album);
        self.album_artist = self.album_artist.take().or(other.album_artist);
        self.track = self.track.or(other.track);
        self.disc = self.disc.or(other.disc);
        self.year = self.year.or(other.year);
        self.genre = self.genre.take().or(other.genre);
        self.comment = self.comment.take().or(other.comment);
        self.cover = self.cover.take().or(other.cover);
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagReport {
    pub carried: usize,
    pub dropped: Vec<TagField>,
}

impl fmt::Display for TagReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let labels: Vec<_> = self.dropped.iter().map(|field| field.label()).collect();
        write!(f, "{}", labels.join(", "))
    }
}

impl AudioTags {
    pub fn present(&self) -> Vec<TagField> {
        TagField::ALL
            .into_iter()
            .filter(|field| self.has(*field))
            .collect()
    }

    pub fn count(&self) -> usize {
        self.present().len()
    }

    pub fn text_bytes(&self) -> usize {
        [
            &self.title,
            &self.artist,
            &self.album,
            &self.album_artist,
            &self.genre,
            &self.comment,
        ]
        .into_iter()
        .flatten()
        .map(String::len)
        .sum()
    }

    pub fn art_bytes(&self) -> usize {
        self.cover.as_ref().map_or(0, |cover| cover.data.len())
    }

    pub fn fit_to(&self, container: TagContainer) -> (AudioTags, TagReport) {
        let mut fitted = self.clone();
        let mut report = TagReport::default();
        let cover_fits = container != TagContainer::Mp4Ilst
            || self.cover.as_ref().and_then(CoverArt::mp4_class).is_some();
        for field in self.present() {
            if container.holds(field) && (field != TagField::Cover || cover_fits) {
                report.carried += 1;
            } else {
                fitted.clear(field);
                report.dropped.push(field);
            }
        }
        (fitted, report)
    }

    fn has(&self, field: TagField) -> bool {
        match field {
            TagField::Title => self.title.is_some(),
            TagField::Artist => self.artist.is_some(),
            TagField::Album => self.album.is_some(),
            TagField::AlbumArtist => self.album_artist.is_some(),
            TagField::Track => self.track.is_some(),
            TagField::Disc => self.disc.is_some(),
            TagField::Year => self.year.is_some(),
            TagField::Genre => self.genre.is_some(),
            TagField::Comment => self.comment.is_some(),
            TagField::Cover => self.cover.is_some(),
        }
    }

    fn clear(&mut self, field: TagField) {
        match field {
            TagField::Title => self.title = None,
            TagField::Artist => self.artist = None,
            TagField::Album => self.album = None,
            TagField::AlbumArtist => self.album_artist = None,
            TagField::Track => self.track = None,
            TagField::Disc => self.disc = None,
            TagField::Year => self.year = None,
            TagField::Genre => self.genre = None,
            TagField::Comment => self.comment = None,
            TagField::Cover => self.cover = None,
        }
    }
}
