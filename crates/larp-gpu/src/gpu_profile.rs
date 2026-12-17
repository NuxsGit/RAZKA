//! Diagnostic AMD architecture identification. It never enables GPU features.
//!
//! RDNA 1 IDs below come from Linux amdgpu's PCI table at commit
//! 426c963dc35117b206c5e74993efa201c8e8db85 (Navi 10/12/14).
//! RDNA 2/4 use the existing translator classifiers; RDNA 3 uses the
//! existing Glass allowlist. These tables are intentionally incomplete.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Architecture {
    Rdna1,
    Rdna2,
    Rdna3,
    Rdna4,
    OtherAmd,
    OtherVendor,
}

impl Architecture {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Rdna1 => "rdna1",
            Self::Rdna2 => "rdna2",
            Self::Rdna3 => "rdna3",
            Self::Rdna4 => "rdna4",
            Self::OtherAmd => "unknown-amd",
            Self::OtherVendor => "non-amd",
        }
    }
}

pub(crate) fn classify(vendor: u32, device: u32) -> Architecture {
    if vendor != 0x1002 {
        return Architecture::OtherVendor;
    }
    let rdna1 = matches!(
        device,
        0x7310
            | 0x7312
            | 0x7318
            | 0x7319
            | 0x731A
            | 0x731B
            | 0x731E
            | 0x731F
            | 0x7340
            | 0x7341
            | 0x7347
            | 0x734F
            | 0x7360
            | 0x7362
    );
    let rdna2 = larp_shader::emit::rdna2_device(device);
    let rdna3 = matches!(
        device,
        0x744C | 0x747E | 0x73F0 | 0x7480 | 0x7483 | 0x7499 | 0x749F
    );
    let rdna4 = larp_shader::emit::rdna4_device(device);
    // Conflicting or missing evidence is unknown, never a guessed profile.
    match (rdna1, rdna2, rdna3, rdna4) {
        (true, false, false, false) => Architecture::Rdna1,
        (false, true, false, false) => Architecture::Rdna2,
        (false, false, true, false) => Architecture::Rdna3,
        (false, false, false, true) => Architecture::Rdna4,
        _ => Architecture::OtherAmd,
    }
}

#[cfg(test)]
mod tests {
    use super::{Architecture::*, classify};

    #[test]
    fn recognizes_documented_families_without_guessing() {
        assert_eq!(classify(0x1002, 0x731f), Rdna1);
        assert_eq!(classify(0x1002, 0x73bf), Rdna2);
        assert_eq!(classify(0x1002, 0x744c), Rdna3);
        assert_eq!(classify(0x1002, 0x7590), Rdna4);
        assert_eq!(classify(0x1002, 0x73f0), OtherAmd);
        assert_eq!(classify(0x1002, 0xffff), OtherAmd);
        assert_eq!(classify(0x10de, 0x7590), OtherVendor);
    }
}
