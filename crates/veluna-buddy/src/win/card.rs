//! The buddy's own small window for words and buttons: a question to
//! answer, good news, its menu. Drawn with Direct2D into a layered window.

use windows::{
    Win32::{
        Foundation::{COLORREF, D2DERR_RECREATE_TARGET, HWND, POINT, RECT, SIZE},
        Graphics::{
            Direct2D::{
                Common::{
                    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
                    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_PIXEL_FORMAT,
                },
                D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED,
                D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT,
                D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1DCRenderTarget,
                ID2D1Factory, ID2D1SolidColorBrush,
            },
            DirectWrite::{
                DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_METRICS, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                DWRITE_WORD_WRAPPING_EMERGENCY_BREAK, DWRITE_WORD_WRAPPING_NO_WRAP,
                DWriteCreateFactory, IDWriteFactory, IDWriteTextLayout,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, HDC},
        },
        UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow},
    },
    core::{HSTRING, Result, w},
};
use windows_numerics::Vector2;

use super::surface::Surface;

/// A choice in the card, by its place among all that can be pressed.
#[derive(Clone, Debug, PartialEq)]
pub struct Button<A> {
    pub label: String,
    pub act: A,
    /// Filled with the accent.
    pub main: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row<A> {
    pub label: String,
    /// Small, at the end of the row.
    pub hint: String,
    pub act: A,
    pub line_before: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec<A> {
    /// Over the title, in the accent.
    pub over: String,
    pub title: String,
    pub text: String,
    /// In a box of its own, whole, scrolled when it does not fit.
    pub code: String,
    pub more: String,
    pub foot: String,
    pub buttons: Vec<Button<A>>,
    pub rows: Vec<Row<A>>,
    /// In pixels at 100 %.
    pub width: f32,
}

impl<A> Default for Spec<A> {
    fn default() -> Self {
        Self {
            over: String::new(),
            title: String::new(),
            text: String::new(),
            code: String::new(),
            more: String::new(),
            foot: String::new(),
            buttons: Vec::new(),
            rows: Vec::new(),
            width: 300.0,
        }
    }
}

/// Around the card, for its shadow and tail.
const MARGIN: f32 = 18.0;
const PAD: f32 = 14.0;
const CODE_HIGHEST: f32 = 168.0;
const TAIL: f32 = 8.0;

struct Look {
    back: D2D1_COLOR_F,
    line: D2D1_COLOR_F,
    ink: D2D1_COLOR_F,
    soft: D2D1_COLOR_F,
    box_back: D2D1_COLOR_F,
    hover: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    accent_ink: D2D1_COLOR_F,
}

const fn color(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a,
    }
}

fn look(dark: bool) -> Look {
    if dark {
        Look {
            back: color(34, 31, 30, 0.975),
            line: color(255, 255, 255, 0.13),
            ink: color(250, 247, 243, 1.0),
            soft: color(250, 247, 243, 0.64),
            box_back: color(0, 0, 0, 0.3),
            hover: color(255, 255, 255, 0.1),
            accent: color(217, 119, 87, 1.0),
            accent_ink: color(30, 16, 10, 1.0),
        }
    } else {
        Look {
            back: color(253, 251, 248, 0.98),
            line: color(60, 40, 30, 0.14),
            ink: color(40, 30, 26, 1.0),
            soft: color(40, 30, 26, 0.66),
            box_back: color(60, 40, 30, 0.07),
            hover: color(60, 40, 30, 0.08),
            accent: color(190, 90, 58, 1.0),
            accent_ink: color(255, 255, 255, 1.0),
        }
    }
}

/// Direct2D and DirectWrite, kept while the buddy lives.
pub struct Pens {
    target: ID2D1DCRenderTarget,
    factory: ID2D1Factory,
    write: IDWriteFactory,
}

impl Pens {
    pub fn new() -> Result<Self> {
        // SAFETY: Plain factory creation; the results are owned here.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            })?;
            Ok(Self {
                target,
                factory,
                write,
            })
        }
    }

    fn layout(&self, text: &str, font: Font, scale: f32, width: f32) -> Result<IDWriteTextLayout> {
        let (family, size, weight) = font.look();
        let text: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: All arguments live through these calls.
        unsafe {
            let format = self.write.CreateTextFormat(
                &HSTRING::from(family),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size * scale,
                w!(""),
            )?;
            if font == Font::Line {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let sign = self.write.CreateEllipsisTrimmingSign(&format)?;
                format.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &sign,
                )?;
            } else {
                // A long path or token breaks rather than leave the box.
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
            }
            self.write
                .CreateTextLayout(&text, &format, width.max(1.0), 1.0e6)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Font {
    Over,
    Title,
    Text,
    Small,
    Code,
    Button,
    Line,
}

impl Font {
    const fn look(self) -> (&'static str, f32, DWRITE_FONT_WEIGHT) {
        match self {
            Self::Over => ("Segoe UI", 11.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::Title => ("Segoe UI", 14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::Text => ("Segoe UI", 12.5, DWRITE_FONT_WEIGHT_NORMAL),
            Self::Small => ("Segoe UI", 11.0, DWRITE_FONT_WEIGHT_NORMAL),
            Self::Code => ("Consolas", 12.0, DWRITE_FONT_WEIGHT_NORMAL),
            Self::Button => ("Segoe UI", 12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD),
            Self::Line => ("Segoe UI", 12.5, DWRITE_FONT_WEIGHT_NORMAL),
        }
    }
}

fn measure(layout: &IDWriteTextLayout) -> (f32, f32) {
    let mut metrics = DWRITE_TEXT_METRICS::default();
    // SAFETY: A live layout and a local out-parameter.
    let _ = unsafe { layout.GetMetrics(&mut metrics) };
    (
        metrics.widthIncludingTrailingWhitespace.ceil(),
        metrics.height.ceil(),
    )
}

type Area = (f32, f32, f32, f32);

struct Text {
    layout: IDWriteTextLayout,
    x: f32,
    y: f32,
    accent: bool,
    soft: bool,
}

/// A card's parts, measured once and drawn as often as the pointer moves.
pub struct Card<A> {
    pub spec: Spec<A>,
    surface: Surface,
    scale: f32,
    dark: bool,
    texts: Vec<Text>,
    /// The code's box, its text and the text's whole height.
    code: Option<(Area, IDWriteTextLayout, f32)>,
    scroll: f32,
    /// Where each button and then each row is, in the window.
    areas: Vec<Area>,
    labels: Vec<(IDWriteTextLayout, f32, f32)>,
    lines: Vec<f32>,
    /// The card without its margin.
    body: Area,
    pub hot: Option<usize>,
    /// The tail's middle, in the window, and whether it is at the top.
    tail: (f32, bool),
}

impl<A: Clone> Card<A> {
    pub fn new(pens: &Pens, spec: Spec<A>, scale: f32, dark: bool) -> Result<Self> {
        let px = |value: f32| value * scale;
        let (left, inner) = (px(MARGIN + PAD), px(spec.width - 2.0 * PAD));
        let mut y = px(MARGIN + PAD - 2.0);
        let mut texts = Vec::new();
        let mut put = |y: &mut f32, text: &str, font, accent, soft, after: f32| -> Result<()> {
            if !text.is_empty() {
                let layout = pens.layout(text, font, scale, inner)?;
                let (_, height) = measure(&layout);
                texts.push(Text {
                    layout,
                    x: left,
                    y: *y,
                    accent,
                    soft,
                });
                *y += height + px(after);
            }
            Ok(())
        };
        put(&mut y, &spec.over, Font::Over, true, false, 2.0)?;
        put(&mut y, &spec.title, Font::Title, false, false, 4.0)?;
        put(&mut y, &spec.text, Font::Text, false, true, 6.0)?;
        let mut code = None;
        if !spec.code.is_empty() {
            let layout = pens.layout(&spec.code, Font::Code, scale, inner - px(20.0))?;
            let (_, whole) = measure(&layout);
            let height = (whole + px(16.0)).min(px(CODE_HIGHEST));
            let hidden = whole + px(16.0) > height + 1.0;
            code = Some(((left, y, inner, height), layout, whole));
            y += height + px(6.0);
            if hidden {
                put(&mut y, &spec.more, Font::Small, true, false, 4.0)?;
            }
        }
        put(&mut y, &spec.foot, Font::Small, false, true, 6.0)?;

        let mut areas = Vec::new();
        let mut labels = Vec::new();
        if !spec.buttons.is_empty() {
            y += px(4.0);
            let height = px(32.0);
            let gap = px(8.0);
            let mut x = left;
            for button in &spec.buttons {
                let layout = pens.layout(&button.label, Font::Button, scale, inner)?;
                let (width, text_height) = measure(&layout);
                let width = (width + px(26.0)).min(inner);
                if x > left && x + width > left + inner + 0.5 {
                    x = left;
                    y += height + gap;
                }
                areas.push((x, y, width, height));
                labels.push((
                    layout,
                    x + (width
                        - measure(&pens.layout(&button.label, Font::Button, scale, inner)?).0)
                        / 2.0,
                    y + (height - text_height) / 2.0,
                ));
                x += width + gap;
            }
            y += height;
        }
        let mut lines = Vec::new();
        for row in &spec.rows {
            if row.line_before {
                y += px(5.0);
                lines.push(y);
                y += px(5.0);
            }
            let height = px(31.0);
            let row_left = left - px(6.0);
            let mut room = inner - px(8.0);
            if !row.hint.is_empty() {
                let hint = pens.layout(&row.hint, Font::Small, scale, inner)?;
                let (width, text_height) = measure(&hint);
                texts.push(Text {
                    layout: hint,
                    x: left + inner - width - px(2.0),
                    y: y + (height - text_height) / 2.0,
                    accent: false,
                    soft: true,
                });
                room -= width + px(8.0);
            }
            let layout = pens.layout(&row.label, Font::Line, scale, room)?;
            let (_, text_height) = measure(&layout);
            areas.push((row_left, y, inner + px(12.0), height));
            labels.push((layout, left + px(4.0), y + (height - text_height) / 2.0));
            y += height;
        }
        let body = (
            px(MARGIN),
            px(MARGIN),
            px(spec.width),
            y + px(PAD - 2.0) - px(MARGIN),
        );
        let width = (body.2 + 2.0 * px(MARGIN)).ceil() as i32;
        let height = (body.3 + 2.0 * px(MARGIN)).ceil() as i32;
        Ok(Self {
            surface: Surface::new(width, height)?,
            tail: (width as f32 / 2.0, false),
            spec,
            scale,
            dark,
            texts,
            code,
            scroll: 0.0,
            areas,
            labels,
            lines,
            body,
            hot: None,
        })
    }

    pub fn size(&self) -> (i32, i32) {
        (self.surface.width, self.surface.height)
    }

    /// Where to put the window so that the card speaks for who stands at
    /// `head` to `feet` of `x`: over it, or under it without room.
    pub fn place(&mut self, x: f32, head: f32, feet: f32, work: RECT) -> POINT {
        let (width, height) = self.size();
        let margin = (MARGIN * self.scale) as i32;
        let left = (x as i32 - width / 2).clamp(
            work.left - margin / 2,
            (work.right - width + margin / 2).max(work.left - margin / 2),
        );
        let gap = (2.0 * self.scale) as i32;
        let mut top = head as i32 - height + margin / 2 - gap;
        let under = top < work.top - margin;
        if under {
            top = (feet as i32 - margin / 2 + gap).min(work.bottom - height + margin);
        }
        let edge = self.scale * (MARGIN + 22.0);
        self.tail = (
            (x - left as f32).clamp(edge, (width as f32 - edge).max(edge)),
            under,
        );
        POINT { x: left, y: top }
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        self.areas.iter().position(|&(left, top, width, height)| {
            x >= left && x < left + width && y >= top && y < top + height
        })
    }

    pub fn act(&self, index: usize) -> Option<A> {
        let buttons = self.spec.buttons.len();
        if index < buttons {
            self.spec
                .buttons
                .get(index)
                .map(|button| button.act.clone())
        } else {
            self.spec
                .rows
                .get(index - buttons)
                .map(|row| row.act.clone())
        }
    }

    pub fn choices(&self) -> usize {
        self.areas.len()
    }

    /// Turns the wheel over the code: `true` if it moved.
    pub fn scroll(&mut self, by: f32) -> bool {
        let Some(((.., height), _, whole)) = &self.code else {
            return false;
        };
        let most = (whole + 16.0 * self.scale - height).max(0.0);
        let to = (self.scroll + by * self.scale).clamp(0.0, most);
        let moved = (to - self.scroll).abs() > 0.5;
        self.scroll = to;
        moved
    }

    pub fn draw(&self, pens: &Pens) -> Result<()> {
        let look = look(self.dark);
        let target = &pens.target;
        let px = |value: f32| value * self.scale;
        let bounds = RECT {
            left: 0,
            top: 0,
            right: self.surface.width,
            bottom: self.surface.height,
        };
        // SAFETY: The device context and every brush and layout outlive the
        // drawing between BeginDraw and EndDraw, all on this thread.
        unsafe {
            target.BindDC(self.surface.dc, &bounds)?;
            target.BeginDraw();
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            target.Clear(Some(&color(0, 0, 0, 0.0)));
            let brush = |color: &D2D1_COLOR_F| -> Result<ID2D1SolidColorBrush> {
                target.CreateSolidColorBrush(color, None)
            };
            let round = |(x, y, width, height): Area, radius: f32| D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + width,
                    bottom: y + height,
                },
                radiusX: radius,
                radiusY: radius,
            };
            let (x, y, width, height) = self.body;
            let shade = brush(&color(0, 0, 0, if self.dark { 0.04 } else { 0.022 }))?;
            for ring in 0..12u8 {
                let grow = px(f32::from(ring) * 1.1);
                target.FillRoundedRectangle(
                    &round(
                        (
                            x - grow,
                            y - grow + px(3.0),
                            width + 2.0 * grow,
                            height + 2.0 * grow,
                        ),
                        px(16.0) + grow,
                    ),
                    &shade,
                );
            }
            let back = brush(&look.back)?;
            let line = brush(&look.line)?;
            target.FillRoundedRectangle(&round(self.body, px(16.0)), &back);
            target.DrawRoundedRectangle(
                &round((x + 0.5, y + 0.5, width - 1.0, height - 1.0), px(15.5)),
                &line,
                1.0,
                None,
            );
            // The tail, towards who speaks.
            let (middle, top) = self.tail;
            let (base, tip) = if top {
                (y + 1.0, y - px(TAIL))
            } else {
                (y + height - 1.0, y + height + px(TAIL))
            };
            let path = pens.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            let point = |x: f32, y: f32| Vector2 { X: x, Y: y };
            sink.BeginFigure(point(middle - px(TAIL), base), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&[point(middle, tip), point(middle + px(TAIL), base)]);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            target.FillGeometry(&path, &back, None);

            let ink = brush(&look.ink)?;
            let soft = brush(&look.soft)?;
            let accent = brush(&look.accent)?;
            let accent_ink = brush(&look.accent_ink)?;
            let hover = brush(&look.hover)?;
            let options = D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
            if let Some((area, layout, _)) = &self.code {
                target.FillRoundedRectangle(&round(*area, px(9.0)), &brush(&look.box_back)?);
                let clip = D2D_RECT_F {
                    left: area.0,
                    top: area.1 + px(5.0),
                    right: area.0 + area.2,
                    bottom: area.1 + area.3 - px(5.0),
                };
                target.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                target.DrawTextLayout(
                    point(area.0 + px(10.0), area.1 + px(8.0) - self.scroll),
                    layout,
                    &ink,
                    options,
                );
                target.PopAxisAlignedClip();
            }
            for at in &self.lines {
                target.DrawLine(
                    point(x + px(PAD), *at),
                    point(x + width - px(PAD), *at),
                    &line,
                    1.0,
                    None,
                );
            }
            for (index, area) in self.areas.iter().enumerate() {
                let hot = self.hot == Some(index);
                let (layout, left, top) = &self.labels[index];
                let main = self.spec.buttons.get(index).map(|button| button.main);
                match main {
                    Some(true) => {
                        target.FillRoundedRectangle(&round(*area, px(9.0)), &accent);
                        if hot {
                            target.FillRoundedRectangle(&round(*area, px(9.0)), &hover);
                        }
                    }
                    Some(false) => {
                        target.FillRoundedRectangle(&round(*area, px(9.0)), &hover);
                        if hot {
                            target.FillRoundedRectangle(&round(*area, px(9.0)), &hover);
                        }
                    }
                    None if hot => {
                        target.FillRoundedRectangle(&round(*area, px(8.0)), &hover);
                    }
                    None => {}
                }
                let pen = if main == Some(true) {
                    &accent_ink
                } else {
                    &ink
                };
                target.DrawTextLayout(
                    point(*left, *top),
                    layout,
                    pen,
                    options | D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
            }
            for text in &self.texts {
                let pen = if text.accent {
                    &accent
                } else if text.soft {
                    &soft
                } else {
                    &ink
                };
                target.DrawTextLayout(point(text.x, text.y), &text.layout, pen, options);
            }
            match target.EndDraw(None, None) {
                Err(error) if error.code() == D2DERR_RECREATE_TARGET => Err(error),
                other => other,
            }
        }
    }

    /// Shows what was drawn, at `at`, with `alpha` of it.
    pub fn show(&self, hwnd: HWND, at: POINT, alpha: f32) -> Result<()> {
        push(hwnd, self.surface.dc, at, self.size(), alpha)
    }
}

/// Puts a picture on a layered window.
pub(super) fn push(
    hwnd: HWND,
    dc: HDC,
    at: POINT,
    (width, height): (i32, i32),
    alpha: f32,
) -> Result<()> {
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: (alpha.clamp(0.0, 1.0) * 255.0) as u8,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: A live layered window of ours and a live memory context; the
    // structures live through the call.
    unsafe {
        UpdateLayeredWindow(
            hwnd,
            None,
            Some(&at),
            Some(&SIZE {
                cx: width,
                cy: height,
            }),
            Some(dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
    }
}
