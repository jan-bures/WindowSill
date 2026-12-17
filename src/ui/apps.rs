use super::*;

fn quiet(mut t: Theme) -> Theme {
    t.hover = t.fg.alpha(0.06);
    t
}

pub(crate) fn grid_columns(w: f32) -> usize {
    ((w / 96.).floor() as usize).max(2)
}

pub(crate) fn category_columns(w: f32) -> usize {
    (((w + 12.) / 168.).floor() as usize).max(2)
}

fn app_grid(s: &State, t: Theme, w: f32, ids: &[usize], detail: bool) -> El {
    let cols = grid_columns(w);
    let width = (w / cols as f32).floor();
    let mut grid = col().w(w);
    for chunk in ids.chunks(cols) {
        let mut line = row().size(w, 90.).min_h(90.);
        for &i in chunk {
            let a = &s.apps[i];
            let key = if detail {
                format!("detail-{i}")
            } else {
                format!("app-{i}")
            };
            line = line.child(tip(
                s,
                hit_button(s, quiet(t), Hit::App(i), key, &a.source.name)
                    .size(width, 88.)
                    .radius(7.)
                    .child(normal_icon(t, a, 36.).absolute(((width - 36.) / 2.).round(), 7.))
                    .child(
                        label(&a.source.name, 13., 400., t.fg)
                            .w(width - 8.)
                            .align(rune::Align::Center)
                            .max_lines(2)
                            .absolute(4., 47.),
                    ),
                &a.source.name,
            ));
        }
        grid = grid.child(line);
    }
    grid
}

pub(super) fn catalog_grid(s: &State, t: Theme, w: f32, height: f32) -> El {
    let mut out = col().key("all-apps").label("All apps").role("group").w(w);
    if s.prefs.app_view == board::AppView::Category {
        return categories(s, t, w, out);
    }
    let sections = catalog::sections(&s.apps);
    let last = sections.keys().next_back().copied();
    for (letter, ids) in sections {
        let mut section = col().key(format!("bucket-{letter}")).w(w).child(tip(
            s,
            btn(
                format!("all-section-{letter}"),
                format!("Jump to letter {letter}"),
                quiet(t),
            )
            .size(w, 32.)
            .min_h(32.)
            .radius(6.)
            .px(10.)
            .child(label(letter.to_string(), 14., 600., t.fg))
            .child(el().grow(1.))
            .on_press(move |s: &mut State, tx: &mut Tx| s.open_jump(letter, tx)),
            "Jump to letter",
        ));
        if s.prefs.app_view == board::AppView::List {
            for i in ids {
                let a = &s.apps[i];
                section = section.child(tip(
                    s,
                    hit_button(s, quiet(t), Hit::App(i), format!("app-{i}"), &a.source.name)
                        .size(w, 40.)
                        .min_h(40.)
                        .radius(6.)
                        .child(normal_icon(t, a, 26.).absolute(10., 7.))
                        .child(
                            label(&a.source.name, 14., 400., t.fg)
                                .truncate()
                                .w(w - 60.)
                                .absolute(48., 10.),
                        ),
                    &a.source.name,
                ));
            }
        } else {
            section = section.child(app_grid(s, t, w, &ids, false));
        }
        // Even a single app under the final letter must permit a top-aligned jump.
        if Some(letter) == last {
            section = section.min_h(height);
        }
        out = out.child(section);
    }
    out
}

fn back(t: Theme, key: &str) -> El {
    btn(key, "Back", quiet(t))
        .size(76., 32.)
        .radius(6.)
        .gap(8.)
        .child(glyph('\u{e76b}', 12., t.fg))
        .child(label("Back", 14., 400., t.fg))
}

pub(super) fn index(t: Theme, w: f32, h: f32, jump: &editor::Jump) -> El {
    let mut letters = col().w(216.).gap(6.);
    for chunk in jump.letters.chunks(4) {
        let mut line = row().w(216.).min_h(44.).gap(8.);
        for &(c, active) in chunk {
            let title = c.to_string();
            let key = format!("jump-{c}");
            let cell = if active {
                btn(key, &title, quiet(t))
                    .radius(6.)
                    .on_press(move |s: &mut State, tx: &mut Tx| s.close_jump(Some(c), tx))
            } else {
                el().center()
                    .key(key)
                    .role("button")
                    .label(&title)
                    .disabled(true)
            };
            line = line.child(cell.size(48., 44.).child(label(
                title,
                18.,
                400.,
                if active { t.fg } else { t.muted.alpha(0.38) },
            )));
        }
        letters = letters.child(line);
    }
    let top = ((h - 44. - 344.) / 2.).floor().max(0.);
    el().key("letter-index")
        .role("dialog")
        .label("Jump to letter")
        .on_any_press(|s: &mut State, _, _, _| s.pointer_press())
        .modal_tx(false, |s: &mut State, tx| s.close_jump(None, tx))
        .size(w, h)
        .child(heading(t, w, "All").child(
            back(t, "index-back").on_press(|s: &mut State, tx: &mut Tx| s.close_jump(None, tx)),
        ))
        .child(
            col()
                .key("index-scroll")
                .size(w, h - 44.)
                .absolute(0., 44.)
                .scroll(ScrollSpec::default())
                .child(el().min_h(top))
                .child(row().w(w).min_h(344.).center().child(letters)),
        )
}

fn count(n: usize) -> String {
    format!("{n} {}", if n == 1 { "app" } else { "apps" })
}

fn categories(s: &State, t: Theme, w: f32, mut out: El) -> El {
    let cols = category_columns(w);
    let width = ((w - 12. * (cols - 1) as f32) / cols as f32).floor();
    let side = ((width - 16.) / 2.).floor().min(76.);
    let start = (width / 2. - side).floor();
    out = out.gap(12.);
    for group in catalog::category_groups(&s.apps).chunks(cols) {
        let mut line = row()
            .key(format!("cards-{}", group[0].0))
            .w(w)
            .gap(12.)
            .min_h(164.);
        for &(name, ref ids) in group {
            let title = format!("{name}, {}", count(ids.len()));
            let trigger = |key: String| {
                tip(
                    s,
                    btn(&key, &title, quiet(t)).on_press(move |s: &mut State, tx: &mut Tx| {
                        s.open_category(name, key.clone(), tx)
                    }),
                    &title,
                )
            };
            let mut card = el()
                .key(format!("card-{name}"))
                .size(width, 132.)
                .radius(10.)
                .border(1., t.fg.alpha(0.08))
                .fill(if s.prefs.dark {
                    WHITE.alpha(0.06)
                } else {
                    t.field.alpha(0.65)
                });
            let (direct, preview) = catalog::category_slots(ids);
            for (slot, &i) in direct.iter().enumerate() {
                let app = &s.apps[i];
                card = card.child(tip(
                    s,
                    hit_button(
                        s,
                        quiet(t),
                        Hit::App(i),
                        format!("app-{i}"),
                        &app.source.name,
                    )
                    .size(side, 58.)
                    .radius(7.)
                    .absolute(
                        start + side * (slot % 2) as f32,
                        8. + 58. * (slot / 2) as f32,
                    )
                    .child(normal_icon(t, app, 36.)),
                    &app.source.name,
                ));
            }
            if !preview.is_empty() {
                let mut cluster = trigger(format!("category-{name}"))
                    .size(46., 46.)
                    .radius(7.)
                    .fill(t.fg.alpha(0.045))
                    .hover_fill(t.fg.alpha(0.11))
                    .absolute(start + side + ((side - 46.) / 2.).round(), 72.);
                for (j, &i) in preview.iter().enumerate() {
                    cluster = cluster.child(
                        normal_icon(t, &s.apps[i], 16.)
                            .absolute(5. + (j % 2) as f32 * 20., 5. + (j / 2) as f32 * 20.),
                    );
                }
                card = card.child(cluster);
            }
            line = line.child(
                col().w(width).gap(2.).child(card).child(
                    trigger(format!("category-title-{name}"))
                        .size(width, 30.)
                        .radius(6.)
                        .child(label(name, 13., 600., t.fg)),
                ),
            );
        }
        out = out.child(line);
    }
    out
}

pub(super) fn expanded(s: &State, t: Theme, launcher: f32, h: f32, name: &str) -> El {
    let ids = catalog::category_groups(&s.apps)
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, ids)| ids)
        .unwrap_or_default();
    let w = (launcher - 96.).clamp(280., 960.);
    let area = w - 48.;
    let rows = ids.len().div_ceil(grid_columns(area));
    let height = (108. + 90. * rows as f32).min(h - 116.);
    el().key("category-detail")
        .role("dialog")
        .label(name)
        .size(w, height)
        .absolute(((launcher - w) / 2.).round(), ((h - height) / 2.).round())
        .radius(8.)
        .clip_rounded(8.)
        .fill(t.bg.alpha(if s.prefs.dark { 0.91 } else { 0.94 }))
        .border(1., t.fg.alpha(0.12))
        .transition(rune::Transition::opacity().combined(rune::Transition::scale(0.98)))
        .on_any_press(|s: &mut State, _, _, _| s.pointer_press())
        .modal_tx(true, |s: &mut State, tx| s.close_category(tx))
        .child(
            back(t, "category-back")
                .absolute(18., 21.)
                .on_press(|s: &mut State, tx: &mut Tx| s.close_category(tx)),
        )
        .child(
            label(name, 18., 600., t.fg)
                .role("heading")
                .w(w - 200.)
                .align(rune::Align::Center)
                .absolute(100., 17.),
        )
        .child(
            label(count(ids.len()), 13., 400., t.muted)
                .w(w - 200.)
                .align(rune::Align::Center)
                .absolute(100., 44.),
        )
        .child(
            col()
                .key("category-apps")
                .absolute(24., 80.)
                .size(area, height - 108.)
                .scroll(ScrollSpec::default())
                .child(app_grid(s, t, area, &ids, true)),
        )
}
