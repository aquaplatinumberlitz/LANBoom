//! Màu, kiểu chữ, kiểu widget và hình vẽ của launcher (chỉ phần nhìn, không có logic).
use iced::theme::Base;
use iced::{
    Background, Border, Color, ContentFit, Font, Gradient, Length, Point, Radians, Rectangle,
    Shadow, Size, Theme, Vector,
    font::Weight,
    gradient::Linear,
    mouse,
    overlay::menu,
    widget::{button, canvas, container, image, pick_list, text_input},
};
use std::f32::consts::{FRAC_PI_2, PI};

pub const INK: Color = Color::from_rgb(0.03, 0.10, 0.26);
pub const DEEP: Color = Color::from_rgb(0.03, 0.17, 0.46);
pub const SKY: Color = Color::from_rgb(0.09, 0.56, 0.94);
/// Glass chrome over the key art: sky blue at the top of the panel, sea blue
/// at the bottom; `CHROME` is the flat tone for small controls.
pub const PANEL_TOP: Color = Color::from_rgba(0.08, 0.36, 0.70, 0.86);
pub const PANEL_BOTTOM: Color = Color::from_rgba(0.03, 0.14, 0.36, 0.93);
pub const CHROME: Color = Color::from_rgb(0.04, 0.20, 0.46);
pub const MUTED: Color = Color::from_rgb(0.80, 0.90, 1.0);
pub const ORANGE: Color = Color::from_rgb(1.0, 0.50, 0.12);
pub const SUN: Color = Color::from_rgb(1.0, 0.82, 0.24);
pub const MINT: Color = Color::from_rgb(0.36, 0.95, 0.75);
pub const CORAL: Color = Color::from_rgb(1.0, 0.47, 0.47);

pub const BOLD: Font = Font {
    weight: Weight::Bold,
    ..Font::DEFAULT
};
pub const HEAVY: Font = Font {
    weight: Weight::Black,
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

pub fn window(_: &Theme) -> container::Style {
    container::Style::default().background(linear(2.3, DEEP, SKY))
}

fn surface_color(modal_open: bool, paint: u8) -> Color {
    // TinySkia keeps damaged regions between daemon redraws.  A small,
    // monotonic style change makes iced invalidate the complete surface on
    // every state update, including the main screen where no modal is open.
    let tint = f32::from(paint) * 0.00004;
    if modal_open {
        Color::from_rgb(0.03, 0.10, 0.25 + tint)
    } else {
        Color::from_rgb(DEEP.r, DEEP.g, DEEP.b + tint)
    }
}

pub fn surface(theme: &Theme, modal_open: bool, paint: u8) -> iced::theme::Style {
    let mut style = theme.base();
    style.background_color = surface_color(modal_open, paint);
    style
}

pub fn shade(_: &Theme) -> container::Style {
    container::Style::default().background(linear(FRAC_PI_2, alpha(INK, 0.22), alpha(INK, 0.0)))
}

pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(linear(PI, PANEL_TOP, PANEL_BOTTOM)),
        border: Border {
            color: white(0.42),
            width: 1.0,
            radius: 22.0.into(),
        },
        // Shadows extend beyond widget bounds and can survive partial damage.
        ..Default::default()
    }
}

pub fn inset(_: &Theme) -> container::Style {
    container::Style {
        background: Some(alpha(INK, 0.42).into()),
        border: Border {
            radius: 12.0.into(),
            color: white(0.20),
            width: 1.0,
        },
        ..Default::default()
    }
}

pub fn guide_nav(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = segment(selected)(theme, status);
        style.border.radius = 10.0.into();
        style
    }
}

fn brand() -> &'static (image::Handle, Vec<u8>) {
    static BRAND: std::sync::OnceLock<(image::Handle, Vec<u8>)> = std::sync::OnceLock::new();
    BRAND.get_or_init(|| {
        let rgba = ::image::load_from_memory_with_format(
            include_bytes!("../../../../assets/brand/icon-256.png"),
            ::image::ImageFormat::Png,
        )
        .expect("embedded LANBoom icon")
        .into_rgba8()
        .into_raw();
        (image::Handle::from_rgba(256, 256, rgba.clone()), rgba)
    })
}

pub fn logo() -> image::Handle {
    brand().0.clone()
}

pub fn icon_rgba() -> &'static [u8] {
    &brand().1
}

pub fn window_icon() -> Option<iced::window::Icon> {
    iced::window::icon::from_rgba(brand().1.clone(), 256, 256).ok()
}

pub fn scrim(_: &Theme) -> container::Style {
    container::Style::default().background(alpha(INK, 0.60))
}

pub fn modal(_: &Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgb8(15, 33, 67).into()),
        border: Border {
            color: white(0.38),
            width: 1.5,
            radius: 22.0.into(),
        },
        // Avoid blurred drop shadow over the semi-transparent scrim: TinySkia
        // partial damage tracking flickers when hovering controls inside modals.
        ..Default::default()
    }
}

pub fn dropdown(_: &Theme, status: pick_list::Status) -> pick_list::Style {
    pick_list::Style {
        text_color: Color::WHITE,
        placeholder_color: MUTED,
        handle_color: MUTED,
        background: alpha(CHROME, 0.90).into(),
        border: Border {
            color: if status == pick_list::Status::Active {
                white(0.25)
            } else {
                SUN
            },
            width: 1.0,
            radius: 10.0.into(),
        },
    }
}

pub fn secondary(_: &Theme, status: button::Status) -> button::Style {
    button::Style {
        text_color: if status == button::Status::Disabled {
            white(0.45)
        } else {
            Color::WHITE
        },
        background: Some(
            match status {
                button::Status::Hovered => white(0.20),
                button::Status::Pressed => white(0.09),
                _ => white(0.12),
            }
            .into(),
        ),
        border: Border {
            color: white(0.18),
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn toolbar(theme: &Theme, status: button::Status) -> button::Style {
    button::Style {
        background: Some(
            alpha(
                CHROME,
                if status == button::Status::Hovered {
                    0.78
                } else {
                    0.95
                },
            )
            .into(),
        ),
        ..secondary(theme, status)
    }
}

pub fn link(_: &Theme, status: button::Status) -> button::Style {
    button::Style {
        text_color: match status {
            button::Status::Hovered => SUN,
            button::Status::Pressed => ORANGE,
            button::Status::Disabled => white(0.45),
            button::Status::Active => MUTED,
        },
        ..Default::default()
    }
}

pub fn progress(_: &Theme) -> container::Style {
    container::Style::default()
        .background(white(0.13))
        .border(Border::default().rounded(8))
}

pub fn progress_fill(_: &Theme) -> container::Style {
    container::Style::default()
        .background(SUN)
        .border(Border::default().rounded(8))
}

pub fn art(handle: &image::Handle, view: Size) -> image::Image<image::Handle> {
    let image::Handle::Rgba { width, height, .. } = handle else {
        unreachable!("decode_art creates a RGBA handle")
    };
    image::Image::new(handle.clone())
        .width(Length::Fill)
        .height(Length::Fill)
        .crop(cover_crop(*width, *height, view))
        .content_fit(ContentFit::Cover)
}

fn cover_crop(width: u32, height: u32, view: Size) -> Rectangle<u32> {
    let ratio = view.width.max(1.0) / view.height.max(1.0);
    let crop_width = ((height as f32 * ratio).floor() as u32).clamp(1, width);
    let crop_height = ((width as f32 / ratio).floor() as u32).clamp(1, height);
    Rectangle {
        // The window matches the 16:9 art, so this only trims after a resize.
        // At narrow ratios trim mostly the left edge and keep the duel scene
        // on the right; at wide ratios keep the entire bottom edge.
        x: (width - crop_width) * 9 / 10,
        y: height - crop_height,
        width: crop_width,
        height: crop_height,
    }
}

pub fn decode_art(bytes: Option<Vec<u8>>) -> Option<image::Handle> {
    let mut reader =
        ::image::ImageReader::with_format(std::io::Cursor::new(bytes?), ::image::ImageFormat::Jpeg);
    let mut limits = ::image::Limits::default();
    limits.max_image_width = Some(1920);
    limits.max_image_height = Some(1920);
    limits.max_alloc = Some(24 * 1024 * 1024);
    reader.limits(limits);
    let rgba = reader.decode().ok()?.into_rgba8();
    Some(image::Handle::from_rgba(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
    ))
}

/// Decode one transparent launcher layer. The package pins the encoded bytes;
/// the renderer keeps the decoded RGBA handle in memory for the window life.
pub fn decode_layer(bytes: Vec<u8>) -> Option<image::Handle> {
    let reader = ::image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let rgba = reader.decode().ok()?.into_rgba8();
    Some(image::Handle::from_rgba(
        rgba.width(),
        rgba.height(),
        rgba.into_raw(),
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationStyle {
    Calm,
    Playful,
}

impl AnimationStyle {
    pub const ALL: [Self; 2] = [Self::Calm, Self::Playful];

    pub fn id(self) -> &'static str {
        match self {
            Self::Calm => "calm",
            Self::Playful => "playful",
        }
    }

    pub fn from_id(id: &str) -> Self {
        if id.eq_ignore_ascii_case("playful") || id == "2" {
            Self::Playful
        } else {
            Self::Calm
        }
    }
}

/// A 2D layered backdrop. Coordinates are in the 1920×1080 artwork space;
/// the complete scene is scaled and centered to match the static art crop.
pub struct AnimatedBackdrop {
    pub background: image::Handle,
    pub hair: image::Handle,
    pub orb: image::Handle,
    pub phase: f32,
    pub style: AnimationStyle,
}

impl<M> canvas::Program<M> for AnimatedBackdrop {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let scale = (bounds.width / 1920.0).max(bounds.height / 1080.0);
        let ox = (bounds.width - 1920.0 * scale) / 2.0;
        let oy = (bounds.height - 1080.0 * scale) / 2.0;
        frame.with_save(|frame| {
            frame.translate(Vector::new(ox, oy));
            frame.scale(scale);
            frame.draw_image(
                Rectangle {
                    x: 0.0,
                    y: 0.0,
                    width: 1920.0,
                    height: 1080.0,
                },
                iced::widget::canvas::Image::new(self.background.clone()),
            );
            let (hair_amp, orb_amp, hair_speed, orb_speed) = match self.style {
                AnimationStyle::Calm => (2.5, 4.0, 1.25, 0.85),
                AnimationStyle::Playful => (6.0, 9.0, 1.75, 1.15),
            };
            let hair_x = 1260.0 + (self.phase * hair_speed).sin() * hair_amp;
            let hair_y = 172.0 + (self.phase * hair_speed * 0.73).sin() * hair_amp * 0.35;
            frame.with_save(|frame| {
                frame.translate(Vector::new(hair_x, hair_y));
                frame.rotate(Radians((self.phase * hair_speed).sin() * hair_amp * 0.0015));
                frame.draw_image(
                    Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: 364.0,
                        height: 252.0,
                    },
                    iced::widget::canvas::Image::new(self.hair.clone()),
                );
            });
            let orb_x = 1550.0 + (self.phase * orb_speed).sin() * orb_amp;
            let orb_y = 300.0 + (self.phase * orb_speed + 0.8).sin() * orb_amp * 0.5;
            frame.with_save(|frame| {
                frame.translate(Vector::new(orb_x + 105.5, orb_y + 125.0));
                frame.rotate(Radians((self.phase * orb_speed).sin() * 0.035));
                frame.translate(Vector::new(-105.5, -125.0));
                frame.draw_image(
                    Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: 211.0,
                        height: 250.0,
                    },
                    iced::widget::canvas::Image::new(self.orb.clone()),
                );
            });
        });
        vec![frame.into_geometry()]
    }
}

pub fn dot(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.into()),
        border: Border::default().rounded(999),
        shadow: Shadow::default(),
        ..Default::default()
    }
}

pub fn dropdown_menu(_: &Theme) -> menu::Style {
    menu::Style {
        background: Color::from_rgb(0.05, 0.17, 0.38).into(),
        border: Border {
            color: white(0.24),
            width: 1.0,
            radius: 10.0.into(),
        },
        text_color: Color::WHITE,
        selected_text_color: INK,
        selected_background: SUN.into(),
        shadow: Shadow::default(),
    }
}

pub fn segmented(_: &Theme) -> container::Style {
    container::Style {
        background: Some(white(0.06).into()),
        border: Border {
            color: white(0.10),
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn segment(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = status == button::Status::Hovered;
        let pressed = status == button::Status::Pressed;
        button::Style {
            background: if selected {
                Some(Color::WHITE.into())
            } else if hovered || pressed {
                Some(white(if pressed { 0.05 } else { 0.12 }).into())
            } else {
                None
            },
            text_color: if selected {
                INK
            } else if hovered {
                Color::WHITE
            } else {
                MUTED
            },
            border: Border::default().rounded(999),
            shadow: Shadow::default(),
            ..Default::default()
        }
    }
}

pub fn field(_: &Theme, status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Color::from_rgba(0.02, 0.08, 0.22, 0.45).into(),
        border: Border {
            color: match status {
                text_input::Status::Focused { .. } => ORANGE,
                text_input::Status::Hovered => white(0.24),
                _ => white(0.12),
            },
            width: if matches!(status, text_input::Status::Focused { .. }) {
                1.5
            } else {
                1.0
            },
            radius: 12.0.into(),
        },
        icon: MUTED,
        placeholder: alpha(MUTED, 0.55),
        value: Color::WHITE,
        selection: alpha(ORANGE, 0.35),
    }
}

/// Nút chính: cam khi vào chơi, đỏ khi dừng trò chơi, mờ khi chưa bấm được.
pub fn play(stop: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (from, to) = if stop {
            (CORAL, Color::from_rgb(0.86, 0.22, 0.36))
        } else {
            (
                Color::from_rgb(1.0, 0.70, 0.10),
                Color::from_rgb(1.0, 0.40, 0.05),
            )
        };
        match status {
            button::Status::Disabled => button::Style {
                background: Some(white(0.07).into()),
                text_color: white(0.64),
                border: Border {
                    color: white(0.08),
                    width: 1.0,
                    radius: 14.0.into(),
                },
                ..Default::default()
            },
            _ => {
                let hovered = status == button::Status::Hovered;
                let pressed = status == button::Status::Pressed;
                button::Style {
                    background: Some(linear(
                        FRAC_PI_2,
                        if hovered { SUN } else { from },
                        if pressed { from } else { to },
                    )),
                    text_color: INK,
                    border: Border {
                        color: if hovered { white(0.45) } else { white(0.20) },
                        width: 1.0,
                        radius: 14.0.into(),
                    },
                    // Keep Shadow::default() so TinySkia partial-damage overlay redraws
                    // (e.g. pick_list dropdowns above this button) never accumulate blur glow.
                    shadow: Shadow::default(),
                    ..Default::default()
                }
            }
        }
    }
}

fn circle(frame: &mut canvas::Frame, x: f32, y: f32, r: f32, color: Color) {
    frame.fill(&canvas::Path::circle(Point::new(x, y), r), color);
}

fn halo(frame: &mut canvas::Frame, x: f32, y: f32, r: f32, color: Color, strength: f32) {
    let steps = (r / 4.0).clamp(12.0, 48.0) as usize;
    for i in 0..steps {
        let t = 1.0 - i as f32 / steps as f32;
        circle(frame, x, y, r * t, alpha(color, strength / steps as f32));
    }
}

fn sparkle(frame: &mut canvas::Frame, x: f32, y: f32, s: f32, color: Color) {
    let c = Point::new(x, y);
    let path = canvas::Path::new(|p| {
        p.move_to(Point::new(x, y - s));
        p.quadratic_curve_to(c, Point::new(x + s, y));
        p.quadratic_curve_to(c, Point::new(x, y + s));
        p.quadratic_curve_to(c, Point::new(x - s, y));
        p.quadratic_curve_to(c, Point::new(x, y - s));
    });
    frame.fill(&path, color);
}

fn cloud(frame: &mut canvas::Frame, x: f32, y: f32, r: f32) {
    // Một path nhiều hình tròn: phủ một lần nên chỗ chồng nhau không đậm hơn.
    let path = canvas::Path::new(|p| {
        for (dx, dy, k) in [
            (-1.1, 0.25, 0.7),
            (0.0, 0.0, 1.0),
            (1.0, 0.2, 0.75),
            (0.45, 0.35, 0.6),
        ] {
            p.circle(Point::new(x + dx * r, y + dy * r), r * k);
        }
    });
    frame.fill(&path, white(0.08));
}

/// Ánh sáng nền phía sau toàn cửa sổ.
pub struct Backdrop;
impl<M> canvas::Program<M> for Backdrop {
    type State = canvas::Cache;
    fn draw(
        &self,
        cache: &canvas::Cache,
        renderer: &iced::Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        vec![cache.draw(renderer, bounds.size(), |frame| {
            let (w, h) = (bounds.width, bounds.height);
            halo(
                frame,
                w * 0.80,
                h * 0.35,
                380.0,
                Color::from_rgb(0.55, 0.90, 1.0),
                0.30,
            );
            for (cx, cy, k) in [(0.10, 0.20, 1.0), (0.50, 0.10, 0.7), (0.92, 0.80, 0.9)] {
                cloud(frame, w * cx, h * cy, 34.0 * k);
            }
            halo(
                frame,
                w * 0.18,
                h * 1.0,
                340.0,
                Color::from_rgb(0.45, 0.95, 1.0),
                0.22,
            );
            halo(frame, w * 0.45, -40.0, 260.0, Color::WHITE, 0.16);
            for (x, y, s, a) in [
                (0.06, 0.22, 5.0, 0.5),
                (0.52, 0.14, 4.0, 0.4),
                (0.57, 0.62, 3.0, 0.35),
                (0.95, 0.88, 5.0, 0.4),
                (0.62, 0.92, 3.5, 0.3),
                (0.35, 0.08, 3.0, 0.3),
            ] {
                sparkle(frame, w * x, h * y, s, white(a));
            }
        })]
    }
}

#[cfg(test)]
mod tests {
    use super::{DEEP, cover_crop, decode_art, surface_color};
    use iced::Size;

    #[test]
    fn missing_or_invalid_art_selects_the_gradient() {
        assert!(decode_art(None).is_none());
        assert!(decode_art(Some(b"not a JPEG".to_vec())).is_none());
    }

    #[test]
    fn cover_crops_top_or_left_while_keeping_the_logo_edge() {
        let wide = cover_crop(960, 718, Size::new(1280.0, 720.0));
        assert_eq!(
            (wide.x, wide.y, wide.width, wide.height),
            (0, 178, 960, 540)
        );
        let tall = cover_crop(960, 718, Size::new(960.0, 900.0));
        assert_eq!((tall.y, tall.height), (0, 718));
        assert!(tall.x > 0);
        assert!(tall.x + tall.width >= 940);
    }

    #[test]
    fn surface_invalidates_main_screen_between_paints() {
        let first = surface_color(false, 0);
        let next = surface_color(false, 1);
        assert_eq!((first.r, first.g), (DEEP.r, DEEP.g));
        assert!(next.b > first.b);
    }

    #[test]
    fn surface_invalidates_modal_and_main_screen() {
        assert_ne!(surface_color(false, 7), surface_color(false, 8));
        assert_ne!(surface_color(true, 7), surface_color(true, 8));
    }
}
