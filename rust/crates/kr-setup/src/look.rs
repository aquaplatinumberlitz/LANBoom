//! Visual theme and icons for LANBoom Setup, matching the LANBoom palette.
use iced::{
    Background, Border, Color, Font, Gradient, Radians, Theme,
    font::Weight,
    gradient::Linear,
    theme::Base,
    widget::{button, checkbox, container, image, progress_bar, text_input},
    window,
};
use std::sync::OnceLock;

pub const INK: Color = Color::from_rgb(0.03, 0.10, 0.26);
pub const DEEP: Color = Color::from_rgb(0.03, 0.17, 0.46);
pub const SKY: Color = Color::from_rgb(0.09, 0.56, 0.94);
pub const MUTED: Color = Color::from_rgb(0.80, 0.90, 1.0);
pub const ORANGE: Color = Color::from_rgb(1.0, 0.50, 0.12);
pub const MINT: Color = Color::from_rgb(0.36, 0.95, 0.75);
pub const CORAL: Color = Color::from_rgb(1.0, 0.47, 0.47);

pub const BOLD: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};

const fn white(alpha: f32) -> Color {
    Color::from_rgba(1.0, 1.0, 1.0, alpha)
}

const fn alpha(c: Color, a: f32) -> Color {
    Color::from_rgba(c.r, c.g, c.b, a)
}

fn linear(angle: f32, from: Color, to: Color) -> Background {
    Background::Gradient(Gradient::Linear(
        Linear::new(Radians(angle))
            .add_stop(0.0, from)
            .add_stop(1.0, to),
    ))
}

pub fn surface(theme: &Theme, paint: u8) -> iced::theme::Style {
    // TinySkia retains damaged regions between redraws unless the surface color steps slightly.
    let mut style = theme.base();
    style.background_color = Color::from_rgb(DEEP.r, DEEP.g, DEEP.b + f32::from(paint) * 0.00004);
    style
}

pub fn backdrop(_: &Theme) -> container::Style {
    container::Style::default().background(linear(2.3, DEEP, SKY))
}

pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(alpha(INK, 0.91).into()),
        border: Border {
            color: white(0.28),
            width: 1.0,
            radius: 18.0.into(),
        },
        ..Default::default()
    }
}

pub fn inset(_: &Theme) -> container::Style {
    container::Style {
        background: Some(alpha(INK, 0.78).into()),
        border: Border {
            color: white(0.20),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn primary(_: &Theme, status: button::Status) -> button::Style {
    let base = match status {
        button::Status::Disabled => alpha(ORANGE, 0.35),
        button::Status::Hovered | button::Status::Pressed => Color::from_rgb(1.0, 0.58, 0.22),
        button::Status::Active => ORANGE,
    };
    button::Style {
        background: Some(base.into()),
        text_color: if matches!(status, button::Status::Disabled) {
            white(0.60)
        } else {
            Color::WHITE
        },
        border: Border {
            radius: 10.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn danger(_: &Theme, status: button::Status) -> button::Style {
    let base = match status {
        button::Status::Disabled => alpha(CORAL, 0.35),
        button::Status::Hovered | button::Status::Pressed => Color::from_rgb(0.95, 0.34, 0.34),
        button::Status::Active => Color::from_rgb(0.86, 0.26, 0.28),
    };
    button::Style {
        background: Some(base.into()),
        text_color: Color::WHITE,
        border: Border {
            radius: 10.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn secondary(_: &Theme, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered | button::Status::Pressed => white(0.18),
        button::Status::Disabled => white(0.05),
        button::Status::Active => white(0.11),
    };
    button::Style {
        background: Some(bg.into()),
        text_color: if matches!(status, button::Status::Disabled) {
            white(0.45)
        } else {
            Color::WHITE
        },
        border: Border {
            color: white(0.24),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn segment(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if selected {
            alpha(SKY, 0.48)
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            white(0.14)
        } else {
            white(0.06)
        };
        button::Style {
            background: Some(bg.into()),
            text_color: Color::WHITE,
            border: Border {
                color: if selected { SKY } else { white(0.20) },
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn field(_: &Theme, status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: alpha(INK, 0.90).into(),
        border: Border {
            radius: 10.0.into(),
            color: match status {
                text_input::Status::Focused { .. } => ORANGE,
                text_input::Status::Hovered => white(0.32),
                _ => white(0.18),
            },
            width: if matches!(status, text_input::Status::Focused { .. }) {
                1.5
            } else {
                1.0
            },
        },
        icon: MUTED,
        placeholder: white(0.45),
        value: Color::WHITE,
        selection: alpha(SKY, 0.45),
    }
}

pub fn check(_: &Theme, status: checkbox::Status) -> checkbox::Style {
    let checked = matches!(
        status,
        checkbox::Status::Active { is_checked: true }
            | checkbox::Status::Hovered { is_checked: true }
            | checkbox::Status::Disabled { is_checked: true }
    );
    checkbox::Style {
        background: if checked {
            ORANGE.into()
        } else {
            alpha(INK, 0.90).into()
        },
        icon_color: Color::WHITE,
        border: Border {
            radius: 5.0.into(),
            width: 1.2,
            color: if checked { ORANGE } else { white(0.45) },
        },
        text_color: Some(Color::WHITE),
    }
}

pub fn bar(_: &Theme) -> progress_bar::Style {
    progress_bar::Style {
        background: alpha(INK, 0.95).into(),
        bar: linear(0.0, ORANGE, MINT),
        border: Border {
            radius: 6.0.into(),
            width: 1.0,
            color: white(0.20),
        },
    }
}

fn load_brand(bytes: &'static [u8]) -> (image::Handle, Vec<u8>) {
    let rgba = ::image::load_from_memory_with_format(bytes, ::image::ImageFormat::Png)
        .expect("embedded PNG icon")
        .into_rgba8()
        .into_raw();
    (image::Handle::from_rgba(256, 256, rgba.clone()), rgba)
}

fn client_brand() -> &'static (image::Handle, Vec<u8>) {
    static CLIENT: OnceLock<(image::Handle, Vec<u8>)> = OnceLock::new();
    CLIENT.get_or_init(|| load_brand(include_bytes!("../../../../assets/brand/icon-256.png")))
}

fn server_brand() -> &'static (image::Handle, Vec<u8>) {
    static SERVER: OnceLock<(image::Handle, Vec<u8>)> = OnceLock::new();
    SERVER.get_or_init(|| {
        load_brand(include_bytes!(
            "../../../../assets/brand/server-icon-256.png"
        ))
    })
}

pub fn client_logo() -> image::Handle {
    client_brand().0.clone()
}

pub fn server_logo() -> image::Handle {
    server_brand().0.clone()
}

pub fn window_icon() -> Option<window::Icon> {
    window::icon::from_rgba(client_brand().1.clone(), 256, 256).ok()
}
