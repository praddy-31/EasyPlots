use super::*;

pub(super) struct PanelParts {
    pub(super) density: bool,
    pub(super) normed_kde: bool,
    pub(super) cat_notes: Vec<String>,
    pub(super) strip_dodged: bool,
    pub(super) bold_categories: Vec<usize>,
    pub(super) marks: Vec<Mark>,
    pub(super) notes: Vec<Note>,
    pub(super) fit_reports: Vec<String>,
    pub(super) residuals: Vec<Series>,
    pub(super) zero_lines: Vec<bool>,
}

pub(super) fn finish(
    spec: &PanelSpec,
    settings: &FigureSettings,
    b: PanelBuild,
    parts: PanelParts,
) -> Result<Panel, Error> {
    let style = &settings.style;
    let polar = b.polar;
    let xaxis_kind = b.x_kind();
    let names = AutoLabels::of(spec, &b, parts.density, parts.normed_kde);
    let legend = legend(spec, settings, &b, &parts);
    if polar && (spec.logx || spec.logy) {
        return Err(Error::new("polar plots have no log axes"));
    }
    let (zrange, levels) = colour_range(spec, &b.series);
    check_logs(spec, &b.series, xaxis_kind)?;
    let x2 = top_axis(spec, &b.series, xaxis_kind, polar, names.x.clone())?;
    let y2conv = right_axis(spec, &b.series, polar)?;
    let mut refs = second_axis_refs(spec, &b.series, x2.as_ref(), y2conv.as_ref())?;
    for right in parts.zero_lines {
        let lines = if right {
            &mut refs.hlines2
        } else {
            &mut refs.hlines
        };
        if !lines.contains(&0.0) {
            lines.push(0.0);
        }
    }
    let mut spans = spec.spans.clone();
    spans.extend(b.baselines.spans);
    cross_lines(spec, &b.series, &mut refs);
    let inset = inset(spec, xaxis_kind, polar)?;
    check_tick_steps(spec, xaxis_kind, &b.ycategories, polar)?;

    let (auto_x, auto_y) = spec.drawn(names.x, names.y);
    let panel = Panel {
        title: spec.title.clone().filter(|t| !t.is_empty()),
        xlabel: label_or(&spec.xlabel, auto_x),
        ylabel: label_or(&spec.ylabel, auto_y),
        xaxis: xaxis_kind,
        categories: b.categories,
        series: b.series,
        xlim: spec.xlim,
        ylim: spec.ylim,
        xstep: spec.xstep.as_ref().map(|s| s.value),
        ystep: spec.ystep.as_ref().map(|s| s.value),
        y2step: spec.y2step.as_ref().map(|s| s.value),
        hlines: refs.hlines,
        vlines: refs.vlines,
        spans,
        yspans: refs.yspans,
        hlines2: refs.hlines2,
        yspans2: refs.yspans2,
        shapes: spec.shapes.clone(),
        marks: parts.marks,
        ref_labels: refs.labels,
        notes: parts.notes,
        x2,
        y2conv,
        inset,
        legend,
        fit_reports: parts.fit_reports,
        residuals: if spec.residuals {
            parts.residuals
        } else {
            Vec::new()
        },
        residual_of_prev: false,
        hints: Vec::new(),
        grid: spec.grid.unwrap_or(style.grid),
        grid_axis: spec.grid_axis,
        logx: spec.logx,
        logy: spec.logy,
        logy2: spec.logy2,
        axis_color: spec.axis_color,
        y2label: label_or(&spec.y2label, names.y2),
        y2lim: spec.y2lim,
        stacked: spec.stacked,
        box_grouped: b.box_grouped,
        ycategories: b.ycategories,
        cmap: spec
            .cmap
            .as_deref()
            .and_then(Colormap::from_name)
            .unwrap_or(Colormap::DEFAULT),
        zrange,
        zlabel: label_or(&spec.zlabel, names.z),
        levels,
        filled: spec.filled,
        values: spec.values,
        values_format: spec.values_format.clone(),
        polar,
        radians: spec.radians,
        horizontal: spec.horizontal,
        bold_categories: parts.bold_categories,
        cat_notes: parts.cat_notes,
        jitter: spec.jitter,
        ybreak: spec.ybreak.as_ref().map(|b| b.value),
    };
    check_ybreak(spec, &panel)?;
    Ok(panel)
}

impl PanelSpec {
    fn drawn<T>(&self, data_x: T, data_y: T) -> (T, T) {
        if self.horizontal {
            (data_y, data_x)
        } else {
            (data_x, data_y)
        }
    }

    fn values_axis(&self) -> (&'static str, bool) {
        if self.horizontal {
            ("x", self.logx)
        } else {
            ("y", self.logy)
        }
    }
}

fn same(mut names: impl Iterator<Item = String>) -> Option<String> {
    let first = names.next()?;
    names.all(|n| n == first).then_some(first)
}

fn label_or(explicit: &Option<String>, auto: Option<String>) -> Option<String> {
    match explicit {
        Some(s) if s.is_empty() => None,
        Some(s) => Some(s.clone()),
        None => auto,
    }
}

struct AutoLabels {
    x: Option<String>,
    y: Option<String>,
    y2: Option<String>,
    z: Option<String>,
}

impl AutoLabels {
    fn of(spec: &PanelSpec, b: &PanelBuild, density: bool, normed_kde: bool) -> Self {
        let data_names: Vec<(bool, String)> =
            b.info.iter().map(|p| (p.right, p.yname.clone())).collect();
        let left_names = data_names
            .iter()
            .filter(|(r, _)| !r)
            .map(|(_, n)| n.clone());
        let right_names = data_names
            .iter()
            .filter(|(r, _)| *r)
            .map(|(_, n)| n.clone());
        let hist = spec
            .layers
            .iter()
            .all(|l| matches!(l.kind, PlotKind::Hist | PlotKind::Kde))
            || spec.resid_hist;
        let znames = &b.znames;
        let xnames = b.xnames.iter().cloned();
        let grids = !znames.is_empty() && spec.layers.iter().all(|l| l.kind.is_grid());
        let fft = spec.layers.iter().all(|l| l.kind == PlotKind::Fft);
        let (x, y) = if fft {
            (
                Some(
                    if b.fft_hz {
                        "Frequency (Hz)"
                    } else {
                        "Frequency"
                    }
                    .to_owned(),
                ),
                Some(
                    match spec.fft_scale {
                        FftScale::Amplitude => "Amplitude",
                        FftScale::Power => "Power density",
                        FftScale::Db => "Amplitude (dB)",
                    }
                    .to_owned(),
                ),
            )
        } else if hist {
            (
                same(data_names.iter().map(|(_, n)| n.clone())),
                Some(
                    if normed_kde {
                        "Relative density"
                    } else if density {
                        "Density"
                    } else {
                        "Count"
                    }
                    .to_owned(),
                ),
            )
        } else if grids || (!znames.is_empty() && b.xnames.is_empty()) {
            (
                same(znames.iter().map(|z| z.0.clone())).filter(|n| !n.is_empty()),
                same(znames.iter().map(|z| z.1.clone())).filter(|n| !n.is_empty()),
            )
        } else if b.polar {
            (None, None)
        } else if b.has_box || b.has_strip {
            (
                if b.box_grouped { same(xnames) } else { None },
                same(data_names.iter().map(|(_, n)| n.clone())),
            )
        } else if spec.layers.iter().all(|l| l.kind == PlotKind::Qq) {
            (Some("Normal quantile".to_owned()), same(left_names))
        } else {
            (same(xnames), same(left_names))
        };
        AutoLabels {
            x,
            y,
            y2: same(right_names),
            z: same(
                znames
                    .iter()
                    .map(|z| z.2.clone())
                    .chain(b.cnames.iter().cloned()),
            ),
        }
    }
}

fn legend(
    spec: &PanelSpec,
    settings: &FigureSettings,
    b: &PanelBuild,
    parts: &PanelParts,
) -> LegendPos {
    let shown = b
        .series
        .iter()
        .filter(|s| s.grid.is_none() && !(s.is_fit && s.label.is_empty()))
        .count();
    spec.legend.unwrap_or(if b.polar && shown > 1 {
        LegendPos::Out
    } else if (shown > 1 || (spec.stats && parts.cat_notes.is_empty()) || spec.area.is_some())
        && !(b.has_box && !b.box_grouped)
        && !(b.has_strip && !parts.strip_dodged)
    {
        settings.default_legend
    } else {
        LegendPos::Off
    })
}

fn colour_range(spec: &PanelSpec, series: &[Series]) -> ((f64, f64), Vec<f64>) {
    let zvals = series
        .iter()
        .filter_map(|s| s.grid.as_ref())
        .flat_map(|g| g.z.iter().copied())
        .chain(
            series
                .iter()
                .filter_map(|s| s.cvalues.as_ref())
                .flat_map(|c| c.iter().copied()),
        );
    let (mut zlo, mut zhi) = data::finite_range(zvals).unwrap_or((0.0, 1.0));
    if let Some(v) = spec.zlim.0 {
        zlo = v;
    }
    if let Some(v) = spec.zlim.1 {
        zhi = v;
    }
    if zhi <= zlo {
        zhi = zlo + 1.0;
    }
    let levels: Vec<f64> = if series.iter().any(|s| s.kind == PlotKind::Contour) {
        let t = crate::render::ticks::linear(zlo, zhi, spec.levels.unwrap_or(10));
        t.major
            .into_iter()
            .filter(|v| *v > zlo && *v < zhi)
            .collect()
    } else {
        Vec::new()
    };
    ((zlo, zhi), levels)
}

fn check_logs(spec: &PanelSpec, series: &[Series], xaxis_kind: AxisKind) -> Result<(), Error> {
    let logx_data = spec.logx && !spec.horizontal;
    if logx_data && xaxis_kind != AxisKind::Number {
        return Err(Error::new(format!(
            "logx needs numbers on the x axis, but it holds {}",
            axis_kind_name(xaxis_kind)
        )));
    }
    let (values_axis, values_log) = spec.values_axis();
    for (axis, on, values) in [
        (
            "x",
            logx_data,
            series.iter().flat_map(|s| s.x.iter()).collect::<Vec<_>>(),
        ),
        (
            values_axis,
            values_log,
            series
                .iter()
                .filter(|s| !s.right)
                .flat_map(|s| s.y.iter())
                .collect::<Vec<_>>(),
        ),
    ] {
        if on && !values.iter().any(|v| **v > 0.0) {
            return Err(Error::new(format!(
                "log{axis} needs values above zero, and there are none to plot"
            )));
        }
    }
    Ok(())
}

fn top_axis(
    spec: &PanelSpec,
    series: &[Series],
    xaxis_kind: AxisKind,
    polar: bool,
    alias: Option<String>,
) -> Result<Option<TopAxis>, Error> {
    let Some(f) = &spec.x2 else {
        return Ok(None);
    };
    if xaxis_kind != AxisKind::Number || polar {
        return Err(Error::at(
            "a top axis (x2=) needs a bottom axis of plain numbers",
            f.span.clone(),
        ));
    }
    let expr = expr::parse(&f.value).map_err(|m| Error::at(format!("x2: {m}"), f.span.clone()))?;
    let axis = TopAxis {
        expr,
        var: "x",
        label: spec.x2label.clone().filter(|l| !l.is_empty()),
        alias,
    };
    let xs = series.iter().flat_map(|s| s.x.iter().copied());
    check_converted(
        &axis,
        xs,
        spec.xlim,
        f,
        "write the formula with x for the bottom axis's values, e.g. x2=\"1240/x\"",
    )?;
    Ok(Some(axis))
}

fn right_axis(spec: &PanelSpec, series: &[Series], polar: bool) -> Result<Option<TopAxis>, Error> {
    let Some(f) = &spec.y2 else {
        return Ok(None);
    };
    if series.iter().any(|s| s.right) {
        return Err(Error::at(
            "y2= converts the left axis into other units, so it can't go with \
             axis=right columns (those have their own right axis)",
            f.span.clone(),
        ));
    }
    if polar || spec.layers.iter().any(|l| l.kind.is_grid()) {
        return Err(Error::at(
            "a converted right axis (y2=) needs a y axis of plain numbers",
            f.span.clone(),
        ));
    }
    let expr = expr::parse(&f.value).map_err(|m| Error::at(format!("y2: {m}"), f.span.clone()))?;
    let axis = TopAxis {
        expr,
        var: "y",
        label: None,
        alias: None,
    };
    let ys = series.iter().flat_map(|s| s.y.iter().copied());
    check_converted(
        &axis,
        ys,
        spec.ylim,
        f,
        "write the formula with y for the left axis's values, e.g. y2=\"y*1.8+32\"",
    )?;
    Ok(Some(axis))
}

fn check_converted(
    axis: &TopAxis,
    values: impl Iterator<Item = f64>,
    lim: (Option<f64>, Option<f64>),
    f: &Spanned<String>,
    hint: &str,
) -> Result<(), Error> {
    let name = format!("{}2", axis.var);
    let (dlo, dhi) = data::finite_range(values).unwrap_or((f64::NAN, f64::NAN));
    let (lo, hi) = (lim.0.unwrap_or(dlo), lim.1.unwrap_or(dhi));
    if !(lo.is_finite() && hi.is_finite() && hi > lo) {
        return Ok(());
    }
    let samples: Vec<f64> = (0..=64)
        .map(|i| lo + (hi - lo) * f64::from(i) / 64.0)
        .collect();
    let vals = axis.values(&samples).map_err(|m| {
        let m = if m.starts_with("no column") {
            hint.to_owned()
        } else {
            m
        };
        Error::at(format!("{name}: {m}"), f.span.clone())
    })?;
    let rising = vals.windows(2).all(|w| w[1] > w[0]);
    let falling = vals.windows(2).all(|w| w[1] < w[0]);
    if vals.iter().any(|v| !v.is_finite()) || !(rising || falling) {
        return Err(Error::at(
            format!(
                "{name} must keep rising or keep falling across the {} range (and be defined \
                 everywhere on it)",
                axis.var
            ),
            f.span.clone(),
        ));
    }
    Ok(())
}

fn cross_lines(spec: &PanelSpec, series: &[Series], refs: &mut Refs) {
    let Some(Spanned {
        value: Cross::Levels(levels),
        ..
    }) = &spec.cross
    else {
        return;
    };
    for right in [false, true] {
        if !series.iter().any(|s| !s.is_fit && s.right == right) {
            continue;
        }
        let lines = if right {
            &mut refs.hlines2
        } else {
            &mut refs.hlines
        };
        for l in levels {
            if !lines.contains(l) {
                lines.push(*l);
            }
        }
    }
}

fn inset(spec: &PanelSpec, xaxis_kind: AxisKind, polar: bool) -> Result<Option<Inset>, Error> {
    let Some(i) = &spec.inset else {
        return Ok(None);
    };
    let v = i.value;
    if v.x.0.is_nan() {
        return Err(Error::at(
            "inset_at needs an inset= range too, e.g. inset=5:8",
            i.span.clone(),
        ));
    }
    if xaxis_kind != AxisKind::Number || polar {
        return Err(Error::at(
            "an inset needs a number x axis (not dates, names or polar)",
            i.span.clone(),
        ));
    }
    if (spec.logx && v.x.0 <= 0.0) || (spec.logy && v.y.is_some_and(|y| y.0 <= 0.0)) {
        return Err(Error::at(
            "on a log axis the inset's range must be above 0",
            i.span.clone(),
        ));
    }
    Ok(Some(v))
}

fn check_tick_steps(
    spec: &PanelSpec,
    xaxis_kind: AxisKind,
    ycategories: &[String],
    polar: bool,
) -> Result<(), Error> {
    for (step, ok, axis) in [
        (
            &spec.xstep,
            (xaxis_kind == AxisKind::Number || spec.horizontal) && !spec.logx && !polar,
            "x",
        ),
        (
            &spec.ystep,
            !spec.logy && ycategories.is_empty() && !polar && !spec.horizontal,
            "y",
        ),
        (&spec.y2step, true, "right y"),
    ] {
        if let Some(s) = step
            && !ok
        {
            return Err(Error::at(
                format!(
                    "a tick step only works when the {axis} axis shows plain numbers (not \
                     dates, names, log or polar); leave out the third part"
                ),
                s.span.clone(),
            ));
        }
    }
    Ok(())
}

fn check_ybreak(spec: &PanelSpec, panel: &Panel) -> Result<(), Error> {
    let Some(b) = &spec.ybreak else {
        return Ok(());
    };
    let no = |why: &str| Err(Error::at(format!("ybreak {why}"), b.span.clone()));
    if panel.logy {
        return no("skips part of a plain axis: it can't be combined with logy");
    }
    if panel.polar || panel.horizontal || !panel.ycategories.is_empty() {
        return no("works on an upright number axis (not polar, horizontal or heatmap rows)");
    }
    if panel.has_right_axis() || panel.y2conv.is_some() {
        return no("doesn't work with a right-hand axis yet: plot the left axis alone");
    }
    let (lo, hi) = crate::render::left_y_range(panel);
    let (a, z) = b.value;
    if !(lo < a && z < hi) {
        use crate::data::short;
        return no(&format!(
            "must lie inside the y axis, which runs from {} to {} here",
            short(lo),
            short(hi)
        ));
    }
    Ok(())
}
