use super::*;

impl PlotKind {
    fn needs_own_panel(self) -> bool {
        matches!(
            self,
            PlotKind::Box | PlotKind::Violin | PlotKind::Heatmap | PlotKind::Polar | PlotKind::Qq
        )
    }

    fn shares_groups(self) -> bool {
        matches!(self, PlotKind::Box | PlotKind::Violin | PlotKind::Strip)
    }

    fn may_join(self, other: PlotKind) -> bool {
        other == self || (self.shares_groups() && other.shares_groups())
    }
}

pub(super) fn check_layer_mix(spec: &PanelSpec) -> Result<(), Error> {
    if let Some(first) = spec.layers.iter().find(|l| l.kind.needs_own_panel())
        && let Some(other) = spec.layers.iter().find(|l| !first.kind.may_join(l.kind))
    {
        return Err(Error::at(
            format!(
                "{} plots can't share a panel with other plot types — put them in their own \
                 panel with ;",
                first.kind.name()
            ),
            other.file.span.clone(),
        ));
    }
    if spec
        .layers
        .iter()
        .filter(|l| l.kind == PlotKind::Heatmap)
        .count()
        > 1
    {
        return Err(Error::at(
            "one heatmap per panel — start another panel with ;",
            spec.layers[1].file.span.clone(),
        ));
    }
    let boxlike = |k: PlotKind| matches!(k, PlotKind::Box | PlotKind::Violin);
    let has_box = spec.layers.iter().any(|l| boxlike(l.kind));
    let has_strip = spec.layers.iter().any(|l| l.kind == PlotKind::Strip);
    if has_strip
        && has_box
        && let Some(l) = spec
            .layers
            .iter()
            .find(|l| l.x.is_none() && l.group.is_none())
    {
        return Err(Error::at(
            "a strip over boxes or violins needs the groups in a column: x=GROUP on each",
            l.file.span.clone(),
        ));
    }
    if spec.horizontal {
        if let Some(l) = spec.layers.iter().find(|l| !l.kind.is_grouped()) {
            return Err(Error::at(
                format!(
                    "horizontal turns bar, box, violin and strip plots on their side, not {}",
                    l.kind.name()
                ),
                l.file.span.clone(),
            ));
        }
        if spec
            .layers
            .iter()
            .any(|l| !l.right.is_empty() && l.right.iter().any(|r| *r))
        {
            return Err(Error::new(
                "horizontal plots have no right-hand axis (axis=right)",
            ));
        }
        for (on, what) in [
            (spec.x2.is_some(), "x2="),
            (spec.y2.is_some(), "y2="),
            (spec.inset.is_some(), "inset="),
            (spec.residuals, "residuals"),
            (!spec.shapes.is_empty(), "rect=, circle= and segment="),
            (
                spec.logy,
                "logy (the y axis holds the groups; logx for the values)",
            ),
        ] {
            if on {
                return Err(Error::new(format!(
                    "{what} doesn't work with horizontal yet"
                )));
            }
        }
    }
    Ok(())
}

pub(super) fn load_layers(
    spec: &PanelSpec,
    style: &Style,
    lookup: &Lookup,
    cache: &mut DataCache,
    summary: Option<Arc<Table>>,
) -> Result<PanelBuild, Error> {
    let mut b = PanelBuild {
        has_box: spec
            .layers
            .iter()
            .any(|l| matches!(l.kind, PlotKind::Box | PlotKind::Violin)),
        has_strip: spec.layers.iter().any(|l| l.kind == PlotKind::Strip),
        polar: spec.layers.iter().any(|l| l.kind == PlotKind::Polar),
        ..PanelBuild::default()
    };
    for (li, layer) in spec.layers.iter().enumerate() {
        let table = match &summary {
            Some(t) => t.clone(),
            None => {
                let path = lookup.resolve(&layer.file)?;
                cache
                    .get_with(&path, &layer.read)
                    .map_err(|e| e.or_at(layer.file.span.clone()))?
            }
        };
        let keep = rows_kept(layer, &table)?;
        if layer.kind.is_grid() {
            b.push_grid(li, layer, &table, &keep, style)?;
        } else {
            b.push_layer(li, layer, &table, keep, style)?;
        }
    }
    Ok(b)
}

fn rows_kept(layer: &LayerSpec, table: &Table) -> Result<Vec<usize>, Error> {
    let mut keep = filtered_rows(layer, table)?;
    if let Some(f) = &layer.filter
        && keep.is_empty()
    {
        return Err(Error::at(
            format!(
                "where= keeps none of the {} rows of {}",
                table.rows,
                table.file_name()
            ),
            f.span.clone(),
        ));
    }
    if let Some(g) = &layer.group {
        let col = &table.columns[column(table, &g.column)?].data;
        keep.retain(|&r| group_value(col, r).as_deref() == Some(g.value.as_str()));
    }
    keep.retain(|&r| r >= layer.skiprows);
    if layer.every > 1 {
        keep = keep.into_iter().step_by(layer.every).collect();
    }
    if keep.is_empty() {
        return Err(Error::at(
            format!(
                "skiprows= / every= leave none of the {} rows of {}",
                table.rows,
                table.file_name()
            ),
            layer.file.span.clone(),
        ));
    }
    Ok(keep)
}

fn pick(keep: &[usize], v: &[f64]) -> Vec<f64> {
    keep.iter().map(|&i| v[i]).collect()
}

fn pick_column(
    table: &Table,
    keep: &[usize],
    name: &Spanned<String>,
) -> Result<(String, Vec<f64>), Error> {
    let (name, v) = numbers(table, &column_or_calc(table, name)?, &name.span)?;
    Ok((name, pick(keep, &v)))
}

fn number_lists(
    table: &Table,
    keep: &[usize],
    names: &[Spanned<String>],
) -> Result<Vec<Vec<f64>>, Error> {
    names
        .iter()
        .map(|e| pick_column(table, keep, e).map(|(_, v)| v))
        .collect()
}

impl Pending {
    fn of(li: usize, layer: &LayerSpec, table: &Table, yname: String) -> Self {
        Pending {
            layer: li,
            right: false,
            auto_label: layer.label.is_empty(),
            stem: table.file_stem(),
            filter: layer.filter.as_ref().map(|f| f.value.clone()),
            yname,
            color_given: !layer.color.is_empty(),
        }
    }
}

struct LayerData {
    xs: Vec<f64>,
    values: Vec<(String, Vec<f64>, std::ops::Range<usize>)>,
    errs: Vec<Vec<f64>>,
    errs_low: Vec<Vec<f64>>,
    xerr: Option<Vec<f64>>,
    cvals: Option<Vec<f64>>,
}

impl PanelBuild {
    fn push_grid(
        &mut self,
        li: usize,
        layer: &LayerSpec,
        table: &Table,
        keep: &[usize],
        style: &Style,
    ) -> Result<(), Error> {
        let g = grid_layer(layer, table, keep)?;
        let kind = if layer.kind == PlotKind::Heatmap {
            self.categories = g.xlabels.clone();
            self.ycategories = g.ylabels.clone();
            AxisKind::Category
        } else {
            AxisKind::Number
        };
        match &self.xaxis {
            None => self.xaxis = Some((kind, layer.file.span.clone())),
            Some((k, span)) if *k != kind => {
                return Err(Error::at(
                    "a contour needs number axes; this layer's x axis holds something else",
                    span.clone(),
                ));
            }
            _ => {}
        }
        self.znames
            .push((g.xname.clone(), g.yname.clone(), g.zname.clone()));
        let mut s = Series::new(
            layer.kind,
            per_column(&layer.label, 0).unwrap_or_else(|| g.zname.clone()),
            Vec::new(),
            Vec::new(),
            per_column(&layer.color, 0).unwrap_or(style.foreground),
        );
        s.width = layer.width.unwrap_or(style.line_width * 0.7);
        s.alpha = layer.alpha.unwrap_or(1.0);
        s.alpha_set = layer.alpha.is_some();
        s.grid = Some(g.grid);
        self.series.push(s);
        self.info.push(Pending::of(li, layer, table, g.zname));
        Ok(())
    }

    fn push_layer(
        &mut self,
        li: usize,
        layer: &LayerSpec,
        table: &Table,
        mut keep: Vec<usize>,
        style: &Style,
    ) -> Result<(), Error> {
        let (x, ys) = choose_columns(layer, table)?;
        if let Some(wanted) = layer.groups.as_ref().filter(|_| layer.group.is_none()) {
            self.keep_groups(&x, table, wanted, &mut keep)?;
        }
        let x_span = layer
            .x
            .as_ref()
            .map_or(layer.file.span.clone(), |s| s.span.clone());
        let (kind, xs) = self.x_values(layer, &x, table, &keep, &x_span)?;
        let mut d = self.read_columns(layer, table, &keep, xs, &ys)?;
        if layer.dropna {
            d.drop_blank_rows(layer)?;
        }
        self.take_baselines(layer, kind, &mut d)?;
        if layer.derive != Derive::None {
            derive(layer, kind, x_span, self.xnames.last(), &mut d)?;
        }
        if layer.between {
            return self.push_between(li, layer, table, d, style);
        }
        self.push_columns(li, layer, table, d, style)
    }

    fn keep_groups(
        &mut self,
        x: &XValues,
        table: &Table,
        wanted: &Spanned<Vec<String>>,
        keep: &mut Vec<usize>,
    ) -> Result<(), Error> {
        let text_x = match x {
            XValues::Column(i) => match &table.columns[*i].data {
                ColumnData::Text(v) => Some((v, table.columns[*i].name.clone())),
                _ => None,
            },
            _ => None,
        };
        let Some((v, name)) = text_x else {
            return Err(Error::at(
                "groups= picks groups of by=COLUMN, or of a text x column",
                wanted.span.clone(),
            ));
        };
        let mut found: Vec<String> = Vec::new();
        for &r in keep.iter() {
            let g = v[r].trim();
            if !g.is_empty() && !found.iter().any(|f| f == g) {
                found.push(g.to_owned());
            }
        }
        let order = choose_groups(found, Some(wanted), &format!("\"{name}\""))?;
        keep.retain(|&r| order.iter().any(|g| g == v[r].trim()));
        for g in order {
            if !self.categories.contains(&g) {
                self.categories.push(g);
            }
        }
        Ok(())
    }

    fn x_values(
        &mut self,
        layer: &LayerSpec,
        x: &XValues,
        table: &Table,
        keep: &[usize],
        x_span: &std::ops::Range<usize>,
    ) -> Result<(AxisKind, Vec<f64>), Error> {
        let categories = &mut self.categories;
        let (mut kind, xs): (AxisKind, Vec<f64>) = match x {
            XValues::Index => (
                AxisKind::Number,
                keep.iter().map(|&i| (i + 1) as f64).collect(),
            ),
            XValues::Calc(v) => (AxisKind::Number, pick(keep, v)),
            XValues::Column(i) => match &table.columns[*i].data {
                ColumnData::Number(v) => (AxisKind::Number, pick(keep, v)),
                ColumnData::Date(v) => (AxisKind::Date, pick(keep, v)),
                ColumnData::Text(v) => {
                    let pos =
                        keep.iter()
                            .map(|&r| v[r].trim())
                            .map(|name| {
                                let idx = categories.iter().position(|c| c == name).unwrap_or_else(
                                    || {
                                        categories.push(name.to_owned());
                                        categories.len() - 1
                                    },
                                );
                                idx as f64
                            })
                            .collect();
                    (AxisKind::Category, pos)
                }
            },
        };
        match layer.kind.x_shows() {
            XShows::Column => {}
            XShows::Values => kind = AxisKind::Number,
            XShows::Frequencies => {
                if kind == AxisKind::Category {
                    return Err(Error::at(
                        "fft needs numbers or dates on x (evenly spaced, like times)",
                        x_span.clone(),
                    ));
                }
                self.fft_hz |= kind == AxisKind::Date;
                kind = AxisKind::Number;
            }
            XShows::Groups => {
                if layer.x.is_some() || matches!(x, XValues::Column(_)) {
                    if kind != AxisKind::Category {
                        return Err(Error::at(
                            format!(
                                "{} plots group by a text column (e.g. x=site); leave out x to \
                                 compare columns",
                                layer.kind.name()
                            ),
                            x_span.clone(),
                        ));
                    }
                    self.box_grouped = true;
                }
                kind = AxisKind::Category;
            }
        }
        match &self.xaxis {
            None => self.xaxis = Some((kind, x_span.clone())),
            Some((k, _)) if *k != kind => {
                return Err(Error::at(
                    format!(
                        "this x column holds {} but an earlier one holds {} — one plot can't \
                         mix them",
                        axis_kind_name(kind),
                        axis_kind_name(*k)
                    ),
                    x_span.clone(),
                ));
            }
            _ => {}
        }
        if layer.kind == PlotKind::Bar && kind == AxisKind::Category {
            self.check_one_bar_per_name(layer, &xs, x_span)?;
        }
        self.xnames.push(match x {
            XValues::Index => "Row".to_owned(),
            XValues::Calc(_) => layer
                .x
                .as_ref()
                .map_or_else(String::new, |s| s.value.clone()),
            XValues::Column(i) => table.columns[*i].name.clone(),
        });
        Ok((kind, xs))
    }

    fn check_one_bar_per_name(
        &self,
        layer: &LayerSpec,
        xs: &[f64],
        x_span: &std::ops::Range<usize>,
    ) -> Result<(), Error> {
        let mut count = vec![0usize; self.categories.len()];
        for x in xs {
            if let Some(c) = count.get_mut(*x as usize) {
                *c += 1;
            }
        }
        let Some((c, n)) = count.iter().enumerate().find(|(_, n)| **n > 1) else {
            return Ok(());
        };
        let col = layer.x.as_ref().map_or("x", |x| x.value.as_str());
        Err(Error::at(
            format!(
                "\"{}\" comes {n} times in {col}, so its bars would hide each other — add \
                 stat=mean (or stat=median) for one bar per {col} with error bars, or use strip \
                 or box to show every value",
                self.categories[c]
            ),
            x_span.clone(),
        ))
    }

    fn read_columns(
        &mut self,
        layer: &LayerSpec,
        table: &Table,
        keep: &[usize],
        xs: Vec<f64>,
        ys: &YColumns,
    ) -> Result<LayerData, Error> {
        let errs = number_lists(table, keep, &layer.err)?;
        let errs_low = number_lists(table, keep, &layer.err_low)?;
        if errs.len() > 1 && errs.len() != ys.len() {
            return Err(Error::at(
                format!(
                    "give one err column, or one for each of the {} y columns",
                    ys.len()
                ),
                layer.err[0].span.start..layer.err.last().unwrap().span.end,
            ));
        }
        let xerr = match &layer.xerr {
            Some(e) => Some(pick_column(table, keep, e)?.1),
            None => None,
        };
        let cvals = match &layer.c {
            Some(c) => {
                if layer.kind != PlotKind::Scatter {
                    return Err(Error::at(
                        "c= colours scatter points by a number column: use it with scatter \
                         (color= sets one fixed colour)",
                        c.span.clone(),
                    ));
                }
                if layer.group.is_some() {
                    return Err(Error::at(
                        "c= colours by a number and by= by group: keep one of them",
                        c.span.clone(),
                    ));
                }
                if !layer.color.is_empty() {
                    return Err(Error::at(
                        "c= already colours the points: leave out color= (cmap= picks the \
                         colour map)",
                        c.span.clone(),
                    ));
                }
                let (name, v) = pick_column(table, keep, c)?;
                if !v.iter().any(|x| x.is_finite()) {
                    return Err(Error::at(
                        format!("column \"{name}\" has no numbers to colour by"),
                        c.span.clone(),
                    ));
                }
                self.cnames.push(name);
                Some(v)
            }
            None => None,
        };
        if layer.band && errs.is_empty() {
            return Err(Error::at(
                "band shades ±error around the line: add err=COLUMN",
                layer.file.span.clone(),
            ));
        }

        let mut values: Vec<(String, Vec<f64>, std::ops::Range<usize>)> = Vec::new();
        for (col, y_span) in ys {
            let (name, v) = numbers(table, col, y_span)?;
            let mut v = pick(keep, &v);
            if let Some((lo, hi)) = layer.clip {
                for x in &mut v {
                    if *x < lo || *x > hi {
                        *x = f64::NAN;
                    }
                }
            }
            if let Some(n) = layer.smooth {
                v = crate::expr::moving_average(&v, n);
            }
            if !v.iter().any(|v| v.is_finite()) {
                let why = match layer.clip {
                    Some((lo, hi))
                        if pick(keep, &numbers(table, col, y_span)?.1)
                            .iter()
                            .any(|x| x.is_finite()) =>
                    {
                        format!(
                            "column \"{name}\" has no values inside clip={lo}:{hi} (clip applies \
                             to every y column; leave this column out or widen the range)"
                        )
                    }
                    _ => format!("column \"{name}\" has no numbers to plot"),
                };
                return Err(Error::at(why, y_span.clone()));
            }
            values.push((name, v, y_span.clone()));
        }
        Ok(LayerData {
            xs,
            values,
            errs,
            errs_low,
            xerr,
            cvals,
        })
    }

    fn take_baselines(
        &mut self,
        layer: &LayerSpec,
        kind: AxisKind,
        d: &mut LayerData,
    ) -> Result<(), Error> {
        if layer.show_baseline && layer.baseline.is_none() {
            return Err(Error::at(
                "showbaseline draws the fitted baseline: add baseline= with the x ranges to fit \
                 it on, e.g. baseline=0:5,90:100",
                layer.file.span.clone(),
            ));
        }
        let Some(b) = &layer.baseline else {
            return Ok(());
        };
        if !matches!(
            layer.kind,
            PlotKind::Line | PlotKind::Scatter | PlotKind::Step | PlotKind::Area
        ) || layer.between
        {
            return Err(Error::at(
                "baseline= works with line, scatter, step and area plots",
                b.span.clone(),
            ));
        }
        if kind != AxisKind::Number {
            return Err(Error::at(
                "baseline= needs numbers on x (not dates or names)",
                b.span.clone(),
            ));
        }
        let shape = ["constant", "linear", "poly2", "poly3"][b.degree.min(3)];
        for (k, (name, v, _)) in d.values.iter_mut().enumerate() {
            let (coef, used) =
                crate::analysis::baseline(&d.xs, v, b.degree, &b.ranges).map_err(|m| {
                    Error::at(
                        format!(
                            "baseline of \"{}\": {m}",
                            crate::render::mathtext::plain(name)
                        ),
                        b.span.clone(),
                    )
                })?;
            let ranges: Vec<String> = used
                .iter()
                .map(|(a, c)| format!("{}:{}", data::short(*a), data::short(*c)))
                .collect();
            self.baselines.reports.push(format!(
                "baseline of {} ({shape}, fitted over x = {}): {}{}",
                crate::render::mathtext::plain(name),
                ranges.join(", "),
                poly_text(&coef),
                if layer.show_baseline {
                    " — drawn, not taken off (showbaseline)"
                } else {
                    ""
                }
            ));
            if layer.show_baseline {
                self.baselines.curves.push((self.series.len() + k, coef));
                for r in used {
                    if !self.baselines.spans.contains(&r) {
                        self.baselines.spans.push(r);
                    }
                }
            } else {
                for (x, y) in d.xs.iter().zip(v.iter_mut()) {
                    *y -= crate::analysis::poly(&coef, *x);
                }
            }
        }
        Ok(())
    }

    fn push_between(
        &mut self,
        li: usize,
        layer: &LayerSpec,
        table: &Table,
        mut d: LayerData,
        style: &Style,
    ) -> Result<(), Error> {
        if layer.kind != PlotKind::Area || d.values.len() != 2 {
            return Err(Error::at(
                "between fills an area between two columns: area FILE y=low,high between",
                layer.file.span.clone(),
            ));
        }
        let (high_name, high, _) = d.values.pop().unwrap();
        let (low_name, low, _) = d.values.pop().unwrap();
        let n = self.series.len();
        let mut s = Series::new(
            PlotKind::Area,
            per_column(&layer.label, 0).unwrap_or_else(|| format!("{low_name} – {high_name}")),
            d.xs,
            high,
            per_column(&layer.color, 0).unwrap_or(style.palette[n % style.palette.len()]),
        );
        s.base = Some(low);
        s.width = layer.width.unwrap_or(style.line_width);
        s.alpha = layer.alpha.unwrap_or(1.0);
        s.alpha_set = layer.alpha.is_some();
        s.right = layer.right_at(0);
        self.series.push(s);
        self.info.push(Pending {
            right: layer.right_at(0),
            ..Pending::of(li, layer, table, high_name)
        });
        Ok(())
    }

    fn push_columns(
        &mut self,
        li: usize,
        layer: &LayerSpec,
        table: &Table,
        d: LayerData,
        style: &Style,
    ) -> Result<(), Error> {
        let single = d.values.len() == 1;
        for (option, given) in [
            ("label", layer.label.len()),
            ("color", layer.color.len()),
            ("dash", layer.style.len()),
            ("marker", layer.marker.len()),
            ("axis", layer.right.len()),
        ] {
            if given > 1 && given > d.values.len() {
                return Err(Error::at(
                    format!(
                        "{given} values in {option}= but {} y column{} — one each, in the \
                         same order",
                        d.values.len(),
                        if d.values.len() == 1 { "" } else { "s" }
                    ),
                    layer.file.span.clone(),
                ));
            }
        }
        for (k, (name, v, _)) in d.values.into_iter().enumerate() {
            let label = match layer.label.as_slice() {
                [l] if single => l.clone(),
                [l] => format!("{l} {name}"),
                list => list.get(k).cloned().unwrap_or_else(|| name.clone()),
            };
            let n = self.series.len();
            let marker = per_column(&layer.marker, k)
                .unwrap_or_else(|| marker_for(layer.kind, layer.markers, style, n));
            let mut s = Series::new(
                layer.kind,
                label,
                d.xs.clone(),
                v,
                per_column(&layer.color, k).unwrap_or(style.palette[n % style.palette.len()]),
            );
            s.style = per_column(&layer.style, k)
                .or_else(|| {
                    (!style.line_styles.is_empty())
                        .then(|| style.line_styles[n % style.line_styles.len()])
                })
                .unwrap_or_else(|| {
                    if is_line_kind(layer.kind) {
                        self.next_dash()
                    } else {
                        LineStyle::Solid
                    }
                });
            s.width = layer.width.unwrap_or(style.line_width);
            s.marker = marker;
            s.alpha = layer.alpha.unwrap_or(1.0);
            s.alpha_set = layer.alpha.is_some();
            s.right = layer.right_at(k);
            s.step = layer.step;
            s.yerr = d.errs.get(if d.errs.len() == 1 { 0 } else { k }).cloned();
            s.yerr_lo = d
                .errs_low
                .get(if d.errs_low.len() == 1 { 0 } else { k })
                .cloned();
            s.band = layer.band;
            s.xerr = d.xerr.clone();
            if let Some(c) = &d.cvals {
                if c.len() != s.x.len() {
                    return Err(Error::at(
                        "c= needs one value per point: it can't follow stat=, slope or integral",
                        layer
                            .c
                            .as_ref()
                            .map_or(layer.file.span.clone(), |c| c.span.clone()),
                    ));
                }
                s.cvalues = Some(c.clone());
            }
            s.by_layer = layer.group.as_ref().map(|g| g.column.span.start);
            self.series.push(s);
            self.info.push(Pending {
                right: layer.right_at(k),
                auto_label: layer
                    .group
                    .as_ref()
                    .map_or(per_column(&layer.label, k).is_none(), |g| !g.labelled),
                color_given: per_column(&layer.color, k).is_some(),
                ..Pending::of(li, layer, table, name)
            });
        }
        Ok(())
    }

    fn next_dash(&self) -> LineStyle {
        let lines = self.series.iter().filter(|s| is_line_kind(s.kind)).count();
        LineStyle::CYCLE[lines % LineStyle::CYCLE.len()]
    }
}

fn marker_for(kind: PlotKind, markers_asked: bool, style: &Style, n: usize) -> Marker {
    if !style.markers.is_empty() && (kind == PlotKind::Scatter || markers_asked) {
        return style.markers[n % style.markers.len()];
    }
    match kind {
        PlotKind::Scatter | PlotKind::Resid | PlotKind::Qq => {
            Marker::CYCLE[n % Marker::CYCLE.len()]
        }
        PlotKind::Line | PlotKind::Step | PlotKind::Polar if markers_asked => {
            Marker::CYCLE[n % Marker::CYCLE.len()]
        }
        PlotKind::Strip => Marker::Circle,
        _ => Marker::None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum XShows {
    Column,
    Values,
    Frequencies,
    Groups,
}

impl PlotKind {
    pub(super) fn x_shows(self) -> XShows {
        match self {
            PlotKind::Hist | PlotKind::Kde => XShows::Values,
            PlotKind::Fft => XShows::Frequencies,
            PlotKind::Box | PlotKind::Violin | PlotKind::Strip => XShows::Groups,
            _ => XShows::Column,
        }
    }
}

impl LayerData {
    fn drop_blank_rows(&mut self, layer: &LayerSpec) -> Result<(), Error> {
        let ok: Vec<bool> = (0..self.xs.len())
            .map(|i| {
                self.xs[i].is_finite()
                    && self.values.iter().all(|(_, v, _)| v[i].is_finite())
                    && self.errs.iter().all(|e| e[i].is_finite())
                    && self.xerr.as_ref().is_none_or(|e| e[i].is_finite())
            })
            .collect();
        let only = |v: &[f64]| -> Vec<f64> {
            v.iter()
                .zip(&ok)
                .filter(|(_, k)| **k)
                .map(|(x, _)| *x)
                .collect()
        };
        self.xs = only(&self.xs);
        for (_, v, _) in &mut self.values {
            *v = only(v);
        }
        self.errs = self.errs.iter().map(|e| only(e)).collect();
        self.errs_low = self.errs_low.iter().map(|e| only(e)).collect();
        self.xerr = self.xerr.as_ref().map(|e| only(e));
        self.cvals = self.cvals.as_ref().map(|c| only(c));
        if self.xs.is_empty() {
            return Err(Error::at(
                "dropna leaves no rows: every row has a blank in a drawn column",
                layer.file.span.clone(),
            ));
        }
        Ok(())
    }
}

fn derive(
    layer: &LayerSpec,
    kind: AxisKind,
    x_span: std::ops::Range<usize>,
    xname: Option<&String>,
    d: &mut LayerData,
) -> Result<(), Error> {
    let word = if layer.derive == Derive::Slope {
        "slope"
    } else {
        "integral"
    };
    if !matches!(
        layer.kind,
        PlotKind::Line | PlotKind::Scatter | PlotKind::Step | PlotKind::Area
    ) || layer.between
    {
        return Err(Error::at(
            format!("{word} works with line, scatter, step and area plots"),
            layer.file.span.clone(),
        ));
    }
    if kind != AxisKind::Number {
        return Err(Error::at(
            format!("{word} needs numbers on x (not dates or names)"),
            x_span,
        ));
    }
    let xname = xname.map_or("x", String::as_str);
    let wrap = |n: &str| {
        if n.contains([' ', '/', '(', '*', '+', '-']) {
            format!("({n})")
        } else {
            n.to_owned()
        }
    };
    for (name, v, _) in &mut d.values {
        *v = match layer.derive {
            Derive::Slope => crate::analysis::slope(&d.xs, v),
            _ => crate::analysis::integral(&d.xs, v),
        };
        *name = match layer.derive {
            Derive::Slope => format!("d{}/d{}", wrap(name), wrap(xname)),
            _ => format!("∫{} d{}", wrap(name), wrap(xname)),
        };
    }
    if !d.errs.is_empty() {
        return Err(Error::at(
            format!("{word} can't carry error bars along; leave out err="),
            layer.err[0].span.clone(),
        ));
    }
    Ok(())
}
