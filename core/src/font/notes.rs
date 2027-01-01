use crate::note::{NoteDetail, NoteKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontNote {
    MetadataDropped,
    PrivateDataDropped,
    CollectionSignatureDropped,
    EotRootStringDropped,
    EotSignatureDropped,
    EotEudcDropped,
}

impl FontNote {
    pub fn code(self) -> &'static str {
        match self {
            Self::MetadataDropped => "font-metadata-dropped",
            Self::PrivateDataDropped => "font-private-data-dropped",
            Self::CollectionSignatureDropped => "font-collection-signature-dropped",
            Self::EotRootStringDropped => "font-eot-root-string-dropped",
            Self::EotSignatureDropped => "font-eot-signature-dropped",
            Self::EotEudcDropped => "font-eot-eudc-dropped",
        }
    }

    fn block(self) -> &'static str {
        match self {
            Self::MetadataDropped => "extended metadata",
            Self::PrivateDataDropped => "private data",
            Self::CollectionSignatureDropped => "collection signature",
            Self::EotRootStringDropped => "EOT root strings",
            Self::EotSignatureDropped => "EOT signature",
            Self::EotEudcDropped => "EOT EUDC font",
        }
    }

    pub fn text(self) -> String {
        format!(
            "Left out the font's {}: the output has no place for it.",
            self.block()
        )
    }

    pub fn detail(self) -> NoteDetail {
        NoteDetail {
            columns: vec![self.block().to_owned()],
            count: Some(1),
            ..NoteDetail::new(NoteKind::FontBlocksDropped)
        }
    }
}
