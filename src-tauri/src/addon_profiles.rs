//! Build-time activation policy. No renderer state or package can opt in.

pub(crate) const LIVE_CONNECTORS: bool = cfg!(feature = "connector-preview");
#[cfg(any(windows, test))]
pub(crate) const OFFICE_PICTURES: bool = cfg!(feature = "office-picture-preview");

#[cfg(test)]
mod tests {

    #[cfg(not(feature = "connector-preview"))]
    #[test]
    fn default_build_denies_live_external_addons() {
        assert!(!std::hint::black_box(super::LIVE_CONNECTORS));
    }

    #[cfg(not(feature = "office-picture-preview"))]
    #[test]
    fn default_build_denies_office_picture_processing() {
        assert!(!std::hint::black_box(super::OFFICE_PICTURES));
    }
}
