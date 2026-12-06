use eframe::egui;

#[derive(Clone, Copy)]
pub(in crate::native_ui) enum WebIcon {
    Windows,
    Linux,
    Apple,
    Steam,
    Code,
    Building,
    Gears,
    Shield,
    Globe,
    Cpu,
    Memory,
    Display,
    Storage,
    Star,
}

impl WebIcon {
    pub(in crate::native_ui) fn text(self, size: f32, color: egui::Color32) -> egui::RichText {
        let (family, glyph) = match self {
            Self::Windows => ("web-brands", "\u{f17a}"),
            Self::Linux => ("web-brands", "\u{f17c}"),
            Self::Apple => ("web-brands", "\u{f179}"),
            Self::Steam => ("web-brands", "\u{f1b6}"),
            Self::Code => ("web-solid", "\u{f121}"),
            Self::Building => ("web-solid", "\u{f1ad}"),
            Self::Gears => ("web-solid", "\u{f085}"),
            Self::Shield => ("web-solid", "\u{f3ed}"),
            Self::Globe => ("web-solid", "\u{f0ac}"),
            Self::Cpu => ("web-solid", "\u{f2db}"),
            Self::Memory => ("web-solid", "\u{f538}"),
            Self::Display => ("web-solid", "\u{f390}"),
            Self::Storage => ("web-solid", "\u{f0a0}"),
            Self::Star => ("web-solid", "\u{f005}"),
        };
        egui::RichText::new(glyph)
            .font(egui::FontId::new(
                size,
                egui::FontFamily::Name(family.into()),
            ))
            .color(color)
    }
}

pub(in crate::native_ui) fn configure_fonts(context: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        (
            "web-brands",
            include_bytes!("../../../assets/fonts/fa-brands-400.ttf").as_slice(),
        ),
        (
            "web-solid",
            include_bytes!("../../../assets/fonts/fa-solid-900.ttf").as_slice(),
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), egui::FontData::from_static(bytes).into());
        fonts
            .families
            .insert(egui::FontFamily::Name(name.into()), vec![name.into()]);
    }
    context.set_fonts(fonts);
}
