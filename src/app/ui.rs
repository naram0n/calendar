//! Panels (drop-down menus, dialogs, the event form, the color picker),
//! built as drawing items plus click areas. One builder feeds both
//! drawing and hit testing, so they always agree.

use std::f32::consts::FRAC_PI_2;

use super::{long_date, App, ColorTarget, Field, FormCheck, Hit, Panel, PICKER_COLORS};
use crate::canvas::{Color, Rect};
use crate::store::{Mark, DAY_MINUTES, SETTING_LABELS};
use crate::text::Align;
use crate::theme::{Palette, Rgb, SLOT_NAMES};

pub enum Item {
    /// Panel background with border and drop shadow.
    Panel {
        r: Rect,
        radius: f32,
    },
    Round {
        r: Rect,
        radius: f32,
        color: Color,
    },
    /// The big header title, scrolled like a ticker when too long.
    Title {
        s: String,
        x: f32,
        base: f32,
        size: f32,
        max_w: f32,
        scroll: Option<f32>,
    },
    Text {
        s: String,
        x: f32,
        base: f32,
        size: f32,
        color: Color,
        align: Align,
    },
    Caret {
        x: f32,
        base: f32,
        size: f32,
    },
    Check {
        r: Rect,
        on: bool,
    },
    Radio {
        cx: f32,
        cy: f32,
        r: f32,
        on: bool,
    },
    Swatch {
        r: Rect,
        color: Rgb,
        radius: f32,
    },
    Delete {
        cx: f32,
        cy: f32,
        s: f32,
    },
    Handle {
        cx: f32,
        cy: f32,
        s: f32,
    },
    Pencil {
        cx: f32,
        cy: f32,
        s: f32,
        vertical: bool,
    },
    Chevron {
        cx: f32,
        cy: f32,
        s: f32,
        angle: f32,
    },
    Dashed {
        r: Rect,
        radius: f32,
    },
    Close {
        cx: f32,
        cy: f32,
        size: f32,
    },
    /// Line between rows while a row is dragged.
    Insert {
        x0: f32,
        x1: f32,
        y: f32,
    },
    /// Restricts the items that follow (None: no limit).
    Clip(Option<Rect>),
}

pub struct Ui {
    /// Panel outline (clicks inside never reach what is below).
    pub rect: Rect,
    pub items: Vec<Item>,
    pub hits: Vec<(Rect, Hit)>,
    body: Hit,
}

impl Ui {
    fn new(rect: Rect, body: Hit) -> Ui {
        Ui {
            rect,
            items: vec![Item::Panel {
                r: rect,
                radius: 0.0,
            }],
            hits: Vec::new(),
            body,
        }
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        for (r, h) in self.hits.iter().rev() {
            if r.contains(x, y) {
                return Some(*h);
            }
        }
        self.rect.contains(x, y).then_some(self.body)
    }
}

/// Maps design units inside a panel to pixels.
#[derive(Clone, Copy)]
struct P {
    x0: f32,
    y0: f32,
    s: f32,
}

impl P {
    fn x(&self, d: f32) -> f32 {
        self.x0 + d * self.s
    }
    fn y(&self, d: f32) -> f32 {
        self.y0 + d * self.s
    }
    fn d(&self, v: f32) -> f32 {
        v * self.s
    }
    fn r(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect::new(self.x(x0), self.y(y0), self.x(x1), self.y(y1))
    }
}

/// Row geometry of the drop-down lists.
struct ListGeom {
    first: f32,
    pitch: f32,
    /// Panel height below the last row baseline.
    tail: f32,
}

const MENU_LIST: ListGeom = ListGeom {
    first: 264.6,
    pitch: 100.5,
    tail: 425.0,
};
const THEME_LIST: ListGeom = ListGeom {
    first: 142.8,
    pitch: 101.8,
    tail: 290.0,
};
/// Type rows of the event form ("No type" first).
const FORM_TYPES: ListGeom = ListGeom {
    first: 881.3,
    pitch: 66.6,
    tail: 80.0,
};
/// Top of the event form, in mockup units.
const FORM_TOP: f32 = 576.993;

impl App {
    fn pal(&self) -> Palette {
        self.palette()
    }

    /// Adds a text field. `max_w` in pixels.
    #[allow(clippy::too_many_arguments)]
    fn field(
        &self,
        ui: &mut Ui,
        f: Field,
        x: f32,
        base: f32,
        size: f32,
        max_w: f32,
        placeholder: &str,
        muted: bool,
    ) {
        let pal = self.pal();
        let l = &self.layout;
        let (txt, caret) = self.field_display(f);
        let empty = txt.is_empty() && caret.is_none();
        let color = if empty || muted { pal.muted } else { pal.text };
        let cap = self.text.cap(size);
        let w;
        if let Some(ci) = caret {
            let caret_x = self.text.caret_x(&txt, ci, size);
            let off = (caret_x - max_w + l.d(6.0)).max(0.0);
            let clip = Rect::new(
                x - l.d(4.0),
                base - cap * 2.0,
                x + max_w + l.d(4.0),
                base + cap,
            );
            ui.items.push(Item::Round {
                r: Rect::new(
                    x - l.d(12.0),
                    base - cap - l.d(16.0),
                    x + max_w + l.d(12.0),
                    base + l.d(16.0),
                ),
                radius: l.d(8.0),
                color: pal.hover,
            });
            ui.items.push(Item::Clip(Some(clip)));
            ui.items.push(Item::Text {
                s: txt,
                x: x - off,
                base,
                size,
                color: pal.text,
                align: Align::Left,
            });
            ui.items.push(Item::Caret {
                x: x - off + caret_x,
                base,
                size,
            });
            ui.items.push(Item::Clip(None));
            w = max_w;
        } else {
            let shown = if empty {
                placeholder.to_string()
            } else {
                self.text.ellipsize(&txt, size, max_w)
            };
            w = self.text.width(&shown, size).max(l.d(140.0)).min(max_w);
            if self.hover == Hit::Field(f) {
                ui.items.push(Item::Round {
                    r: Rect::new(
                        x - l.d(12.0),
                        base - cap - l.d(16.0),
                        x + w + l.d(12.0),
                        base + l.d(16.0),
                    ),
                    radius: l.d(8.0),
                    color: pal.hover,
                });
            }
            ui.items.push(Item::Text {
                s: shown,
                x,
                base,
                size,
                color,
                align: Align::Left,
            });
        }
        ui.hits.push((
            Rect::new(
                x - l.d(12.0),
                base - cap - l.d(16.0),
                x + w + l.d(12.0),
                base + l.d(16.0),
            ),
            Hit::Field(f),
        ));
    }

    fn hover_row(&self, ui: &mut Ui, r: Rect, hit: Hit) {
        if self.hover == hit {
            ui.items.push(Item::Round {
                r,
                radius: self.layout.d(14.0),
                color: self.pal().hover,
            });
        }
    }

    pub fn panel_ui(&self) -> Option<Ui> {
        let p = self.panel?;
        Some(match p {
            Panel::Notifications => self.ui_notifications(),
            Panel::Settings => self.ui_settings(),
            Panel::Themes => self.ui_themes(),
            Panel::ThemeEditor(id) => self.ui_theme_editor(id),
            Panel::SpecialMenu | Panel::HabitMenu => self.ui_menu(p == Panel::HabitMenu),
            Panel::UpdateChart => self.ui_update_chart(),
            Panel::EventForm(id) => self.ui_event_form(id),
        })
    }

    /// Origin of a panel that hangs below header button `i`, right-aligned.
    fn below_button(&self, i: usize, width: f32) -> P {
        let l = &self.layout;
        let b = l.button(i);
        P {
            x0: (b.x1 - l.d(width)).max(l.d(20.0)),
            y0: b.y1 + l.d(30.0),
            s: l.s,
        }
    }

    fn ui_notifications(&self) -> Ui {
        let l = &self.layout;
        let pal = self.pal();
        let width = 1100.0;
        let p = self.below_button(0, width);
        let ups = self.store.upcoming(self.today, self.now_min, 8);
        let rows = ups.len().max(1) as f32;
        let height = 150.0 + rows * 96.0 + 40.0;
        let mut ui = Ui::new(p.r(0.0, 0.0, width, height), Hit::PanelBody);
        ui.items.push(Item::Text {
            s: "Upcoming".into(),
            x: p.x(44.0),
            base: p.y(100.0),
            size: l.d(60.0),
            color: pal.text,
            align: Align::Left,
        });
        let mil = self.store.settings.military;
        if ups.is_empty() {
            ui.items.push(Item::Text {
                s: "No upcoming events".into(),
                x: p.x(44.0),
                base: p.y(214.0),
                size: l.d(46.0),
                color: pal.muted,
                align: Align::Left,
            });
        }
        for (i, e) in ups.iter().enumerate() {
            let top = 150.0 + i as f32 * 96.0;
            let r = p.r(20.0, top, width - 20.0, top + 96.0);
            self.hover_row(&mut ui, r, Hit::Row(i));
            let base = r.cy() + self.text.cap(l.d(46.0)) / 2.0;
            let when = format!(
                "{} {}",
                crate::date::format_mdy_short(e.start_date),
                crate::date::format_time(e.start, mil)
            );
            ui.items.push(Item::Round {
                r: Rect::xywh(p.x(44.0), r.cy() - l.d(16.0), l.d(32.0), l.d(32.0)),
                radius: l.d(8.0),
                color: crate::canvas::rgb(self.store.event_color(e)),
            });
            ui.items.push(Item::Text {
                s: when,
                x: p.x(100.0),
                base,
                size: l.d(40.0),
                color: pal.text,
                align: Align::Left,
            });
            let title = if e.title.is_empty() {
                "Untitled".to_string()
            } else {
                e.title.clone()
            };
            let tx = p.x(480.0);
            ui.items.push(Item::Text {
                s: self
                    .text
                    .ellipsize(&title, l.d(46.0), r.x1 - tx - l.d(20.0)),
                x: tx,
                base,
                size: l.d(46.0),
                color: pal.text,
                align: Align::Left,
            });
            ui.hits.push((r, Hit::Row(i)));
        }
        ui
    }

    fn ui_settings(&self) -> Ui {
        let l = &self.layout;
        let pal = self.pal();
        let width = 1001.5;
        let p = self.below_button(2, width);
        let mut ui = Ui::new(p.r(0.0, 0.0, width, 596.2), Hit::PanelBody);
        let bases = [89.7, 184.9, 273.8, 369.8, 464.8, 558.0];
        let size = l.d(71.0);
        for (i, &b) in bases.iter().enumerate() {
            let row = p.r(16.0, b - 70.0, width - 16.0, b + 22.0);
            self.hover_row(&mut ui, row, Hit::Row(i));
            let base = p.y(b);
            if i == 0 {
                let x = p.x(43.9);
                let w = self.text.width("Time", size);
                ui.items.push(Item::Text {
                    s: "Time".into(),
                    x,
                    base,
                    size,
                    color: pal.text,
                    align: Align::Left,
                });
                let cx = x + w + l.d(43.0);
                ui.items.push(Item::Chevron {
                    cx,
                    cy: base - l.d(19.2),
                    s: l.s * 0.57,
                    angle: 0.0,
                });
                ui.items.push(Item::Text {
                    s: "Day counter".into(),
                    x: cx + l.d(45.0),
                    base,
                    size,
                    color: pal.text,
                    align: Align::Left,
                });
            } else {
                ui.items.push(Item::Text {
                    s: SETTING_LABELS[i].into(),
                    x: p.x(43.9),
                    base,
                    size,
                    color: pal.text,
                    align: Align::Left,
                });
            }
            ui.items.push(Item::Check {
                r: p.r(886.1, b - 38.6, 931.9, b + 7.2),
                on: self.store.settings.flag(i),
            });
            ui.hits.push((row, Hit::Row(i)));
        }
        ui
    }

    /// Rows that fit below `top` (pixels) for a list panel.
    fn visible_rows(&self, top: f32, g: &ListGeom, total: usize) -> (usize, usize) {
        let l = &self.layout;
        let avail = l.h - l.d(40.0) - top - l.d(g.first + g.tail) + l.d(g.pitch);
        let fit = ((avail / l.d(g.pitch)).floor().max(1.0) as usize).min(total.max(1));
        let start = self.list_scroll.min(total.saturating_sub(fit));
        (start, fit.min(total))
    }

    fn insert_line(&self, ui: &mut Ui, p: &P, g: &ListGeom, start: usize, x1: f32) {
        if let Some(super::Drag::Reorder {
            from,
            to,
            moved: true,
            ..
        }) = self.drag
        {
            if from == to {
                return;
            }
            let slot = if to > from { to + 1 } else { to };
            let k = slot as f32 - start as f32;
            let y = p.y(g.first + (k - 1.0) * g.pitch + g.pitch * 0.32);
            ui.items.push(Item::Insert {
                x0: p.x(40.0),
                x1: p.x(x1),
                y,
            });
        }
    }

    fn ui_themes(&self) -> Ui {
        let l = &self.layout;
        let pal = self.pal();
        let width = 1209.0;
        let p = self.below_button(1, width);
        let g = THEME_LIST;
        let n = self.store.themes.len();
        let (start, count) = self.visible_rows(p.y0, &g, n);
        let last = g.first + (count.max(1) as f32 - 1.0) * g.pitch;
        let mut ui = Ui::new(p.r(0.0, 0.0, width, last + g.tail), Hit::PanelBody);
        let size = l.d(71.0);
        for k in 0..count {
            let i = start + k;
            let t = &self.store.themes[i];
            let b = g.first + k as f32 * g.pitch;
            let cy = p.y(b - 18.0);
            let row = p.r(24.0, b - 62.0, width - 24.0, b + 30.0);
            self.hover_row(&mut ui, row, Hit::Row(i));
            ui.items.push(Item::Handle {
                cx: p.x(89.6),
                cy,
                s: l.s,
            });
            ui.items.push(Item::Text {
                s: self.text.ellipsize(&t.name, size, p.d(700.0)),
                x: p.x(169.4),
                base: p.y(b),
                size,
                color: pal.text,
                align: Align::Left,
            });
            ui.items.push(Item::Radio {
                cx: p.x(957.3),
                cy,
                r: p.d(26.8),
                on: t.id == self.store.settings.theme,
            });
            ui.items.push(Item::Pencil {
                cx: p.x(1058.4),
                cy,
                s: l.s,
                vertical: false,
            });
            ui.hits.push((row, Hit::Row(i)));
            ui.hits
                .push((p.r(40.0, b - 62.0, 140.0, b + 30.0), Hit::RowHandle(i)));
            ui.hits
                .push((p.r(910.0, b - 62.0, 1004.0, b + 30.0), Hit::RowRadio(i)));
            ui.hits
                .push((p.r(1010.0, b - 62.0, 1110.0, b + 30.0), Hit::RowEdit(i)));
        }
        self.insert_line(&mut ui, &p, &g, start, 1170.0);
        let dash = p.r(96.0, last + 79.6, 1136.0, last + 217.0);
        self.hover_row(&mut ui, dash, Hit::AddNew);
        ui.items.push(Item::Dashed {
            r: dash,
            radius: p.d(14.0),
        });
        ui.items.push(Item::Text {
            s: "Add new theme".into(),
            x: dash.cx(),
            base: dash.y0 + p.d(87.0),
            size,
            color: pal.muted,
            align: Align::Center,
        });
        ui.hits.push((dash, Hit::AddNew));
        ui
    }

    fn ui_theme_editor(&self, id: u32) -> Ui {
        let l = &self.layout;
        let pal = self.pal();
        let width = 1197.0;
        let p = self.below_button(1, width);
        let mut ui = Ui::new(p.r(0.0, 0.0, width, 1236.9), Hit::PanelBody);
        let Some(ti) = self.store.theme_index(id) else {
            return ui;
        };
        let t = &self.store.themes[ti];
        let size = l.d(71.0);
        let del = p.r(60.0, 85.0, 126.0, 152.0);
        self.hover_row(&mut ui, del, Hit::EditorDelete);
        ui.items.push(Item::Delete {
            cx: p.x(93.3),
            cy: p.y(118.8),
            s: l.s,
        });
        ui.hits.push((del, Hit::EditorDelete));
        if self.editing_field() == Some(Field::ThemeName(id)) {
            self.field(
                &mut ui,
                Field::ThemeName(id),
                p.x(157.4),
                p.y(142.8),
                size,
                p.d(720.0),
                "Theme name",
                false,
            );
        } else {
            let r = p.r(140.0, 80.0, 880.0, 165.0);
            self.hover_row(&mut ui, r, Hit::EditorName);
            ui.items.push(Item::Text {
                s: self.text.ellipsize(&t.name, size, p.d(700.0)),
                x: p.x(157.4),
                base: p.y(142.8),
                size,
                color: pal.text,
                align: Align::Left,
            });
            ui.hits.push((r, Hit::EditorName));
        }
        let radio = p.r(905.0, 85.0, 985.0, 165.0);
        ui.items.push(Item::Radio {
            cx: p.x(945.3),
            cy: p.y(125.0),
            r: p.d(26.8),
            on: self.store.settings.theme == id,
        });
        ui.hits.push((radio, Hit::EditorRadio));
        let back = p.r(1005.0, 80.0, 1085.0, 175.0);
        self.hover_row(&mut ui, back, Hit::EditorBack);
        ui.items.push(Item::Pencil {
            cx: p.x(1044.4),
            cy: p.y(128.5),
            s: l.s,
            vertical: true,
        });
        ui.hits.push((back, Hit::EditorBack));
        let xs = [118.0, 434.7, 746.4];
        let ys = [290.8, 558.0];
        let small = l.d(36.0);
        for slot in 0..6 {
            let (x0, y0) = (xs[slot % 3], ys[slot / 3]);
            let r = p.r(x0, y0, x0 + 298.0, y0 + 147.7);
            ui.items.push(Item::Text {
                s: SLOT_NAMES[slot].into(),
                x: r.cx(),
                base: r.y0 - p.d(14.7),
                size: small,
                color: pal.text,
                align: Align::Center,
            });
            ui.items.push(Item::Swatch {
                r,
                color: t.colors[slot],
                radius: 0.0,
            });
            ui.hits.push((r, Hit::EditorSwatch(slot)));
            let f = Field::Hex(ColorTarget::ThemeSlot(id, slot));
            let hex_w = self.text.width("#000000", small);
            self.field(
                &mut ui,
                f,
                r.cx() - hex_w / 2.0,
                r.y1 + p.d(40.6),
                small,
                hex_w + l.d(30.0),
                "",
                false,
            );
        }
        ui.items.push(Item::Text {
            s: "Click a color to change it".into(),
            x: p.x(118.0),
            base: p.y(860.0),
            size: l.d(40.0),
            color: pal.muted,
            align: Align::Left,
        });
        ui
    }

    fn ui_menu(&self, habits: bool) -> Ui {
        let l = &self.layout;
        let pal = self.pal();
        let width = 1214.2;
        let p = P {
            x0: l.lx(96.038),
            y0: l.y(291.954),
            s: l.s,
        };
        let g = MENU_LIST;
        let n = if habits {
            self.store.habits.len()
        } else {
            self.store.types.len()
        };
        let (start, count) = self.visible_rows(p.y0, &g, n);
        let last = g.first + (count as f32 - 1.0) * g.pitch;
        // The menu shows the header's title (date or habit name) in the same
        // place and size, so opening it moves nothing; the panel grows up
        // to fit it, with some room above.
        let (x, base) = l.date_origin();
        let top = base - self.text.cap(l.date_size()) - l.d(70.0);
        let mut rect = p.r(0.0, 0.0, width, last + g.tail);
        rect.y0 = rect.y0.min(top);
        let title_row = Rect::new(
            rect.x0 + l.d(20.0),
            rect.y0 + l.d(20.0),
            rect.x1 - l.d(20.0),
            p.y(160.0),
        );
        let mut ui = Ui::new(rect, Hit::PanelBody);
        self.hover_row(&mut ui, title_row, Hit::MenuTitle);
        let chev = self.menu_chevron_rect().unwrap_or_default();
        ui.items.push(Item::Chevron {
            cx: chev.cx(),
            cy: chev.cy(),
            s: l.s,
            angle: FRAC_PI_2,
        });
        ui.items.push(Item::Title {
            s: self.title_text(),
            x,
            base,
            size: l.date_size(),
            max_w: self.title_max_w(),
            scroll: self.title_scroll(),
        });
        ui.hits.push((title_row, Hit::MenuTitle));
        let size = l.d(71.0);
        let active = self.active_habit();
        for k in 0..count {
            let i = start + k;
            let (id, name, color, visible) = if habits {
                let h = &self.store.habits[i];
                (h.id, h.name.clone(), h.color, h.visible)
            } else {
                let t = &self.store.types[i];
                (t.id, t.name.clone(), t.color, t.visible)
            };
            let b = g.first + k as f32 * g.pitch;
            let cy = p.y(b - 17.7);
            let row = p.r(24.0, b - 66.0, width - 24.0, b + 28.0);
            if habits && active == Some(id) {
                ui.items.push(Item::Round {
                    r: row,
                    radius: l.d(14.0),
                    color: pal.stripe,
                });
            }
            self.hover_row(&mut ui, row, Hit::Row(i));
            ui.items.push(Item::Handle {
                cx: p.x(62.3),
                cy,
                s: l.s,
            });
            let field = if habits {
                Field::HabitName(id)
            } else {
                Field::TypeName(id)
            };
            if self.editing_field() == Some(field) {
                self.field(
                    &mut ui,
                    field,
                    p.x(142.2),
                    p.y(b),
                    size,
                    p.d(690.0),
                    "Name",
                    false,
                );
            } else {
                ui.items.push(Item::Text {
                    s: self.text.ellipsize(&name, size, p.d(690.0)),
                    x: p.x(142.2),
                    base: p.y(b),
                    size,
                    color: pal.text,
                    align: Align::Left,
                });
                ui.hits.push((row, Hit::Row(i)));
            }
            ui.items.push(Item::Check {
                r: p.r(870.4, b - 40.6, 916.1, b + 5.1),
                on: visible,
            });
            ui.items.push(Item::Swatch {
                r: p.r(961.2, b - 40.6, 1007.0, b + 5.1),
                color,
                radius: p.d(12.0),
            });
            ui.items.push(Item::Delete {
                cx: p.x(1074.5),
                cy,
                s: l.s,
            });
            ui.hits
                .push((p.r(30.0, b - 66.0, 100.0, b + 28.0), Hit::RowHandle(i)));
            ui.hits
                .push((p.r(860.0, b - 60.0, 930.0, b + 24.0), Hit::RowCheck(i)));
            ui.hits
                .push((p.r(950.0, b - 60.0, 1020.0, b + 24.0), Hit::RowSwatch(i)));
            ui.hits
                .push((p.r(1035.0, b - 60.0, 1115.0, b + 24.0), Hit::RowDelete(i)));
        }
        self.insert_line(&mut ui, &p, &g, start, 1170.0);
        let dash = p.r(97.1, last + 232.0, 1123.0, last + 371.0);
        self.hover_row(&mut ui, dash, Hit::AddNew);
        ui.items.push(Item::Dashed {
            r: dash,
            radius: p.d(14.0),
        });
        let label = if habits {
            "Add new habit"
        } else {
            "Add new type"
        };
        ui.items.push(Item::Text {
            s: label.into(),
            x: dash.cx(),
            base: dash.y0 + p.d(87.0),
            size,
            color: pal.muted,
            align: Align::Center,
        });
        ui.hits.push((dash, Hit::AddNew));
        if n > count {
            ui.items.push(Item::Text {
                s: format!("{}-{} of {}", start + 1, start + count, n),
                x: p.x(width - 40.0),
                base: p.y(126.7),
                size: l.d(36.0),
                color: pal.muted,
                align: Align::Right,
            });
        }
        ui
    }

    fn ui_update_chart(&self) -> Ui {
        let l = &self.layout;
        let pal = self.pal();
        let (width, height) = (1013.5, 608.2);
        // Centered in the window.
        let p = P {
            x0: (l.w - l.d(width)) / 2.0,
            y0: (l.h - l.d(height)) / 2.0,
            s: l.s,
        };
        let mut ui = Ui::new(p.r(0.0, 0.0, width, height), Hit::PanelBody);
        let close = p.r(860.0, 35.0, 950.0, 120.0);
        self.hover_row(&mut ui, close, Hit::ChartClose);
        ui.items.push(Item::Close {
            cx: p.x(903.8),
            cy: p.y(77.5),
            size: p.d(30.0),
        });
        ui.hits.push((close, Hit::ChartClose));
        let size = l.d(60.0);
        let Some(h) = self.active_habit().and_then(|h| self.store.habit_index(h)) else {
            ui.items.push(Item::Text {
                s: "No habits yet".into(),
                x: p.x(505.0),
                base: p.y(140.0),
                size,
                color: pal.text,
                align: Align::Center,
            });
            ui.items.push(Item::Text {
                s: "Add one in the Habit chart menu".into(),
                x: p.x(505.0),
                base: p.y(240.0),
                size: l.d(40.0),
                color: pal.muted,
                align: Align::Center,
            });
            return ui;
        };
        let habit = &self.store.habits[h];
        let name = self.text.ellipsize(&habit.name, size, p.d(700.0));
        ui.items.push(Item::Text {
            s: name,
            x: p.x(505.0),
            base: p.y(104.9),
            size,
            color: pal.text,
            align: Align::Center,
        });
        ui.items.push(Item::Text {
            s: long_date(self.selected),
            x: p.x(505.0),
            base: p.y(165.4),
            size,
            color: pal.text,
            align: Align::Center,
        });
        let cur = self.store.mark(habit.id, self.selected);
        for (k, (m, label)) in [(Mark::Yes, "Yes"), (Mark::No, "No"), (Mark::Sorta, "Sorta")]
            .into_iter()
            .enumerate()
        {
            let cx = [197.4, 506.4, 801.7][k];
            let r = p.r(cx - 140.0, 270.0, cx + 140.0, 490.0);
            self.hover_row(&mut ui, r, Hit::ChartMark(m));
            ui.items.push(Item::Radio {
                cx: p.x(cx),
                cy: p.y(328.4),
                r: p.d(26.8),
                on: cur == Some(m),
            });
            ui.items.push(Item::Text {
                s: label.into(),
                x: p.x(cx),
                base: p.y(454.7),
                size: l.d(71.0),
                color: pal.text,
                align: Align::Center,
            });
            ui.hits.push((r, Hit::ChartMark(m)));
        }
        ui.items.push(Item::Text {
            s: "Keys: Y, N, S. Delete clears.".into(),
            x: p.x(505.0),
            base: p.y(560.0),
            size: l.d(34.0),
            color: pal.muted,
            align: Align::Center,
        });
        ui
    }

    /// (first shown, shown, total) type rows of the event form, so the list
    /// scrolls instead of running past the bottom of the window.
    pub(super) fn form_type_rows(&self) -> (usize, usize, usize) {
        let total = 1 + self.store.types.len();
        let (start, count) = self.visible_rows(self.layout.y(FORM_TOP), &FORM_TYPES, total);
        (start, count, total)
    }

    fn ui_event_form(&self, id: u64) -> Ui {
        let l = &self.layout;
        let pal = self.pal();
        let width = 1090.6;
        let kinds: Vec<(u32, String, Rgb)> = self
            .store
            .types
            .iter()
            .map(|t| (t.id, t.name.clone(), t.color))
            .collect();
        let (start, count, _) = self.form_type_rows();
        let g = FORM_TYPES;
        let last = g.first + (count as f32 - 1.0) * g.pitch;
        let p = P {
            x0: l.rx(2545.544),
            y0: l.y(FORM_TOP),
            s: l.s,
        };
        let mut ui = Ui::new(p.r(0.0, 0.0, width, last + g.tail), Hit::PanelBody);
        let Some(e) = self.store.event(id) else {
            return ui;
        };
        let size = l.d(60.0);
        ui.items.push(Item::Text {
            s: "Add/Edit event".into(),
            x: p.x(width / 2.0),
            base: p.y(87.1),
            size,
            color: pal.text,
            align: Align::Center,
        });
        self.field(
            &mut ui,
            Field::Title(id),
            p.x(55.0),
            p.y(204.0),
            size,
            p.d(980.0),
            "Event title...",
            false,
        );

        // Times: "00:00 - 00:00".
        let dash_w = self.text.width(" - ", size);
        let time_w = self
            .text
            .width(&self.field_display(Field::StartTime(id)).0, size)
            .max(p.d(150.0));
        self.field(
            &mut ui,
            Field::StartTime(id),
            p.x(55.0),
            p.y(297.5),
            size,
            time_w,
            "00:00",
            false,
        );
        ui.items.push(Item::Text {
            s: "-".into(),
            x: p.x(55.0) + time_w + dash_w / 2.0,
            base: p.y(297.5),
            size,
            color: pal.text,
            align: Align::Center,
        });
        self.field(
            &mut ui,
            Field::EndTime(id),
            p.x(55.0) + time_w + dash_w,
            p.y(297.5),
            size,
            p.d(330.0),
            "00:00",
            false,
        );

        let all_day = (e.start, e.end) == (0, DAY_MINUTES);
        self.check_row(&mut ui, &p, "All day", 297.5, all_day, FormCheck::AllDay);

        // Dates and "Multiday".
        let multi = e.is_multiday();
        let date_w = self
            .text
            .width(&self.field_display(Field::StartDate(id)).0, size)
            .max(p.d(150.0));
        self.field(
            &mut ui,
            Field::StartDate(id),
            p.x(55.0),
            p.y(381.5),
            size,
            date_w,
            "",
            false,
        );
        ui.items.push(Item::Text {
            s: "-".into(),
            x: p.x(55.0) + date_w + dash_w / 2.0,
            base: p.y(381.5),
            size,
            color: pal.text,
            align: Align::Center,
        });
        self.field(
            &mut ui,
            Field::EndDate(id),
            p.x(55.0) + date_w + dash_w,
            p.y(381.5),
            size,
            p.d(290.0),
            "",
            !multi,
        );
        self.check_row(&mut ui, &p, "Multiday", 381.5, multi, FormCheck::Multiday);

        // Location and "None".
        self.field(
            &mut ui,
            Field::Location(id),
            p.x(55.0),
            p.y(460.8),
            size,
            p.d(620.0),
            "Location...",
            false,
        );
        self.check_row(
            &mut ui,
            &p,
            "None",
            460.8,
            e.location.is_empty(),
            FormCheck::NoLocation,
        );

        // Notification.
        let nr = p.r(30.0, 500.0, 700.0, 565.0);
        ui.items.push(Item::Text {
            s: "Notification?".into(),
            x: p.x(55.0),
            base: p.y(546.3),
            size,
            color: pal.text,
            align: Align::Left,
        });
        self.check_row(&mut ui, &p, "", 546.3, e.notify, FormCheck::Notify);
        ui.hits.push((nr, Hit::Check(FormCheck::Notify)));
        self.field(
            &mut ui,
            Field::NotifyAt(id),
            p.x(55.0),
            p.y(596.8),
            size,
            p.d(330.0),
            "12:00",
            !e.notify,
        );

        // Color, or a type.
        ui.items.push(Item::Text {
            s: "Color".into(),
            x: p.x(55.0),
            base: p.y(739.5),
            size,
            color: pal.text,
            align: Align::Left,
        });
        let sw = p.r(965.0, 694.0, 1011.0, 740.0);
        self.hover_row(&mut ui, sw.expand(l.d(8.0)), Hit::FormColor);
        ui.items.push(Item::Swatch {
            r: sw,
            color: self.store.event_color(e),
            radius: p.d(12.0),
        });
        ui.hits
            .push((p.r(30.0, 690.0, 1040.0, 750.0), Hit::FormColor));
        ui.items.push(Item::Text {
            s: "Or select a type".into(),
            x: p.x(55.0),
            base: p.y(782.5),
            size: l.d(48.0),
            color: pal.muted,
            align: Align::Left,
        });
        let tsize = l.d(71.0) * 0.9;
        let mut rows: Vec<(Option<u32>, String, Option<Rgb>)> =
            vec![(None, "No type".into(), None)];
        rows.extend(kinds.into_iter().map(|(k, n, c)| (Some(k), n, Some(c))));
        for (k, (kind, name, color)) in rows.into_iter().skip(start).take(count).enumerate() {
            let b = g.first + k as f32 * g.pitch;
            let row = p.r(30.0, b - 58.0, 1040.0, b + 10.0);
            self.hover_row(&mut ui, row, Hit::FormType(kind));
            ui.items.push(Item::Text {
                s: self.text.ellipsize(&name, tsize, p.d(780.0)),
                x: p.x(55.0),
                base: p.y(b),
                size: tsize,
                color: pal.text,
                align: Align::Left,
            });
            ui.items.push(Item::Radio {
                cx: p.x(914.5),
                cy: p.y(b - 20.2),
                r: p.d(21.7),
                on: e.kind == kind,
            });
            if let Some(c) = color {
                ui.items.push(Item::Swatch {
                    r: p.r(965.0, b - 40.6, 1011.0, b + 5.1),
                    color: c,
                    radius: p.d(12.0),
                });
            }
            ui.hits.push((row, Hit::FormType(kind)));
        }
        ui
    }

    /// A label right-aligned before a check box at the right edge of the form.
    fn check_row(&self, ui: &mut Ui, p: &P, label: &str, base: f32, on: bool, c: FormCheck) {
        let l = &self.layout;
        let pal = self.pal();
        if !label.is_empty() {
            ui.items.push(Item::Text {
                s: label.into(),
                x: p.x(940.0),
                base: p.y(base),
                size: l.d(60.0),
                color: pal.text,
                align: Align::Right,
            });
        }
        let r = p.r(965.0, base - 37.3, 1011.0, base + 8.5);
        ui.items.push(Item::Check { r, on });
        let w = self.text.width(label, l.d(60.0));
        let hit = Rect::new(
            p.x(940.0) - w - l.d(10.0),
            r.y0 - l.d(8.0),
            r.x1 + l.d(12.0),
            r.y1 + l.d(8.0),
        );
        self.hover_row(ui, hit, Hit::Check(c));
        ui.hits.push((hit, Hit::Check(c)));
    }

    pub fn picker_ui(&self) -> Option<Ui> {
        let (target, anchor) = self.picker?;
        let l = &self.layout;
        let pal = self.pal();
        let (pad, sw, gap) = (l.d(28.0), l.d(70.0), l.d(14.0));
        let w = pad * 2.0 + sw * 4.0 + gap * 3.0;
        let h = pad * 2.0 + sw * 4.0 + gap * 3.0 + l.d(110.0);
        let x0 = (anchor.x0 + l.d(24.0))
            .min(l.w - w - l.d(20.0))
            .max(l.d(10.0));
        let y0 = (anchor.y0 - l.d(24.0))
            .min(l.h - h - l.d(20.0))
            .max(l.d(10.0));
        let rect = Rect::xywh(x0, y0, w, h);
        let mut ui = Ui::new(rect, Hit::PickerBody);
        let current = self.color_of(target);
        for (i, &c) in PICKER_COLORS.iter().enumerate() {
            let (cx, cy) = ((i % 4) as f32, (i / 4) as f32);
            let r = Rect::xywh(
                x0 + pad + cx * (sw + gap),
                y0 + pad + cy * (sw + gap),
                sw,
                sw,
            );
            if current == Some(c) || self.hover == Hit::PickerSwatch(i) {
                ui.items.push(Item::Round {
                    r: r.expand(l.d(7.0)),
                    radius: l.d(14.0),
                    color: pal.text,
                });
            }
            ui.items.push(Item::Swatch {
                r,
                color: c,
                radius: l.d(10.0),
            });
            ui.hits.push((r, Hit::PickerSwatch(i)));
        }
        let base = y0 + h - pad - l.d(24.0);
        let size = l.d(48.0);
        ui.items.push(Item::Swatch {
            r: Rect::xywh(x0 + pad, base - l.d(44.0), l.d(50.0), l.d(50.0)),
            color: current.unwrap_or(0),
            radius: l.d(8.0),
        });
        self.field(
            &mut ui,
            Field::Hex(target),
            x0 + pad + l.d(80.0),
            base,
            size,
            w - pad * 2.0 - l.d(90.0),
            "#RRGGBB",
            false,
        );
        Some(ui)
    }
}
