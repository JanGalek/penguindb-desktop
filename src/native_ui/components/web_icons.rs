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
    CircleCheck,
    CircleXmark,
    Bolt,
    Gauge,
    GaugeHigh,
    Hourglass,
    Volume,
    Image,
    Gamepad,
    Bug,
    Expand,
    Film,
    Save,
    Download,
    Computer,
    ArrowLeft,
    ArrowRight,
    Plus,
    Play,
    Pause,
    Replay,
    CircleQuestion,
    CircleExclamation,
    Laptop,
    User,
    Calendar,
    Gem,
    Coins,
    Medal,
    Award,
    Skull,
    Wrench,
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
            Self::CircleCheck => ("web-solid", "\u{f058}"),
            Self::CircleXmark => ("web-solid", "\u{f057}"),
            Self::Bolt => ("web-solid", "\u{f0e7}"),
            Self::Gauge => ("web-solid", "\u{f624}"),
            Self::GaugeHigh => ("web-solid", "\u{f625}"),
            Self::Hourglass => ("web-solid", "\u{f254}"),
            Self::Volume => ("web-solid", "\u{f028}"),
            Self::Image => ("web-solid", "\u{f03e}"),
            Self::Gamepad => ("web-solid", "\u{f11b}"),
            Self::Bug => ("web-solid", "\u{f188}"),
            Self::Expand => ("web-solid", "\u{f065}"),
            Self::Film => ("web-solid", "\u{f008}"),
            Self::Save => ("web-solid", "\u{f0c7}"),
            Self::Download => ("web-solid", "\u{f019}"),
            Self::Computer => ("web-solid", "\u{e4e5}"),
            Self::ArrowLeft => ("web-solid", "\u{f060}"),
            Self::ArrowRight => ("web-solid", "\u{f061}"),
            Self::Plus => ("web-solid", "\u{f067}"),
            Self::Play => ("web-solid", "\u{f04b}"),
            Self::Pause => ("web-solid", "\u{f04c}"),
            Self::Replay => ("web-solid", "\u{f01e}"),
            Self::CircleQuestion => ("web-solid", "\u{f059}"),
            Self::CircleExclamation => ("web-solid", "\u{f06a}"),
            Self::Laptop => ("web-solid", "\u{f109}"),
            Self::User => ("web-solid", "\u{f007}"),
            Self::Calendar => ("web-solid", "\u{f073}"),
            Self::Gem => ("web-solid", "\u{f3a5}"),
            Self::Coins => ("web-solid", "\u{f51e}"),
            Self::Medal => ("web-solid", "\u{f5a2}"),
            Self::Award => ("web-solid", "\u{f559}"),
            Self::Skull => ("web-solid", "\u{f54c}"),
            Self::Wrench => ("web-solid", "\u{f0ad}"),
        };
        egui::RichText::new(glyph)
            .font(egui::FontId::new(
                size,
                egui::FontFamily::Name(family.into()),
            ))
            .color(color)
    }

    pub(in crate::native_ui) fn label(
        self,
        style: &egui::Style,
        label: &str,
        size: f32,
        color: egui::Color32,
    ) -> egui::WidgetText {
        let mut job = egui::text::LayoutJob::default();
        let font = egui::FontId::proportional(size);
        self.text(size, color)
            .append_to(&mut job, style, font.clone().into(), egui::Align::Center);
        egui::RichText::new(format!(" {label}"))
            .size(size)
            .append_to(&mut job, style, font.into(), egui::Align::Center);
        job.into()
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
