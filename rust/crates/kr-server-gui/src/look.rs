//! Visual theme and icons for BoomServer Linux Desktop GUI (cohesive with LANBoom palette).
use iced::{
    Background, Border, Color, Font, Gradient, Radians, Theme,
    font::Weight,
    gradient::Linear,
    theme::Base,
    widget::{button, checkbox, container, image, text_input},
    window,
};
use std::sync::OnceLock;

pub const INK: Color = Color::from_rgb(0.03, 0.10, 0.24);
pub const DEEP: Color = Color::from_rgb(0.03, 0.17, 0.44);
pub const SKY: Color = Color::from_rgb(0.09, 0.54, 0.90);
pub const MUTED: Color = Color::from_rgb(0.78, 0.89, 1.0);
pub const ORANGE: Color = Color::from_rgb(1.0, 0.50, 0.12);
pub const GREEN: Color = Color::from_rgb(0.18, 0.80, 0.44);
pub const AMBER: Color = Color::from_rgb(0.96, 0.72, 0.14);
pub const CORAL: Color = Color::from_rgb(0.95, 0.36, 0.36);
pub const GRAY: Color = Color::from_rgb(0.58, 0.65, 0.74);

pub const BOLD: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};

pub const MONO: Font = Font::MONOSPACE;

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
    // TinySkia retains damaged regions between redraws unless surface color steps slightly.
    let mut style = theme.base();
    style.background_color = Color::from_rgb(DEEP.r, DEEP.g, DEEP.b + f32::from(paint) * 0.00004);
    style
}

pub fn backdrop(_: &Theme) -> container::Style {
    container::Style::default().background(linear(2.3, DEEP, SKY))
}

pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(alpha(INK, 0.92).into()),
        border: Border {
            color: white(0.28),
            width: 1.0,
            radius: 16.0.into(),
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

pub fn badge(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(alpha(color, 0.20).into()),
        border: Border {
            color: alpha(color, 0.55),
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn dot(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.into()),
        border: Border {
            radius: 999.0.into(),
            ..Default::default()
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
        button::Status::Hovered | button::Status::Pressed => Color::from_rgb(0.95, 0.30, 0.32),
        button::Status::Active => Color::from_rgb(0.84, 0.24, 0.26),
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
        button::Status::Hovered | button::Status::Pressed => white(0.20),
        button::Status::Disabled => white(0.05),
        button::Status::Active => white(0.12),
    };
    button::Style {
        background: Some(bg.into()),
        text_color: if matches!(status, button::Status::Disabled) {
            white(0.42)
        } else {
            Color::WHITE
        },
        border: Border {
            color: white(0.22),
            width: 1.0,
            radius: 9.0.into(),
        },
        ..Default::default()
    }
}

pub fn pill(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if active {
            Color::WHITE
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            white(0.20)
        } else {
            white(0.10)
        };
        button::Style {
            background: Some(bg.into()),
            text_color: if active { INK } else { Color::WHITE },
            border: Border {
                color: white(0.25),
                width: 1.0,
                radius: 999.0.into(),
            },
            ..Default::default()
        }
    }
}

pub fn input(_: &Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused { .. } => SKY,
        text_input::Status::Disabled => white(0.10),
        _ => white(0.24),
    };
    text_input::Style {
        background: alpha(INK, 0.85).into(),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 9.0.into(),
        },
        icon: MUTED,
        placeholder: white(0.45),
        value: if matches!(status, text_input::Status::Disabled) {
            white(0.55)
        } else {
            Color::WHITE
        },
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
            alpha(INK, 0.85).into()
        },
        icon_color: Color::WHITE,
        border: Border {
            color: if checked { ORANGE } else { white(0.45) },
            width: 1.5,
            radius: 5.0.into(),
        },
        text_color: Some(Color::WHITE),
    }
}

fn server_brand() -> &'static (image::Handle, Vec<u8>) {
    static ICON: OnceLock<(image::Handle, Vec<u8>)> = OnceLock::new();
    ICON.get_or_init(|| {
        const PNG: &[u8] = include_bytes!("../../../../assets/brand/server-icon-256.png");
        let rgba = ::image::load_from_memory(PNG)
            .expect("bundled server-icon-256.png")
            .to_rgba8()
            .into_raw();
        (image::Handle::from_rgba(256, 256, rgba.clone()), rgba)
    })
}

pub fn server_icon_rgba() -> &'static [u8] {
    &server_brand().1
}

pub fn server_icon_handle() -> image::Handle {
    server_brand().0.clone()
}

pub fn window_icon() -> Option<window::Icon> {
    window::icon::from_rgba(server_brand().1.clone(), 256, 256).ok()
}

pub fn modal(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(13, 30, 62).into()),
        border: Border {
            color: alpha(AMBER, 0.72),
            width: 1.5,
            radius: 16.0.into(),
        },
        ..Default::default()
    }
}

pub fn scrim(_: &Theme) -> container::Style {
    container::Style::default().background(alpha(INK, 0.72))
}
