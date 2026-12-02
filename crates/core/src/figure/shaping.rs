use super::*;

impl PanelBuild {
    pub(super) fn tell_labels_apart(&mut self) {
        let (series, info) = (&mut self.series, &self.info);
        let clashing = |series: &[Series], i: usize, differ: &dyn Fn(usize) -> bool| -> bool {
            info[i].auto_label
                && (0..series.len())
                    .any(|j| j != i && series[j].label == series[i].label && differ(j))
        };
        let by_file: Vec<bool> = (0..series.len())
            .map(|i| clashing(series, i, &|j| info[j].stem != info[i].stem))
            .collect();
        for (i, clash) in by_file.into_iter().enumerate() {
            if clash {
                series[i].label = format!("{}: {}", info[i].stem, series[i].label);
            }
        }
        let by_filter: Vec<bool> = (0..series.len())
            .map(|i| info[i].filter.is_some() && clashing(series, i, &|_| true))
            .collect();
        for (i, clash) in by_filter.into_iter().enumerate() {
            if let (true, Some(f)) = (clash, &info[i].filter) {
                series[i].label = format!("{} ({f})", series[i].label);
            }
        }
    }

    pub(super) fn normalise(&mut self, spec: &PanelSpec) -> Result<bool, Error> {
        let mut normed_kde = false;
        let x_numbers = self.x_kind() == AxisKind::Number;
        for (i, s) in self.series.iter_mut().enumerate() {
            let Some(n) = &spec.layers[self.info[i].layer].norm else {
                continue;
            };
            if !matches!(
                s.kind,
                PlotKind::Line
                    | PlotKind::Scatter
                    | PlotKind::Step
                    | PlotKind::Area
                    | PlotKind::Kde
                    | PlotKind::Fft
            ) {
                let hint = if s.kind == PlotKind::Hist {
                    " (histograms: density gives area 1)"
                } else {
                    ""
                };
                return Err(Error::at(
                    format!("norm= scales curves: line, scatter, step, area, kde or fft{hint}"),
                    n.span.clone(),
                ));
            }
            let name = crate::render::mathtext::plain(&s.label);
            let finite: Vec<f64> = s.y.iter().copied().filter(|v| v.is_finite()).collect();
            let (lo, hi) = data::finite_range(finite.iter().copied())
                .unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
            let fail = |m: String| Error::at(format!("norm of \"{name}\": {m}"), n.span.clone());
            let (shift, scale) = match n.value {
                Norm::Max if hi > 0.0 => (0.0, hi),
                Norm::Max => return Err(fail("its largest value isn't above zero".into())),
                Norm::First => match finite.first() {
                    Some(f) if *f != 0.0 => (0.0, *f),
                    _ => return Err(fail("its first value is zero".into())),
                },
                Norm::Range if hi > lo => (lo, hi - lo),
                Norm::Range => return Err(fail("all its values are the same".into())),
                Norm::Area => {
                    let xnum = s.kind == PlotKind::Kde || s.kind == PlotKind::Fft || x_numbers;
                    if !xnum {
                        return Err(fail("norm=area needs numbers on x".into()));
                    }
                    let p = crate::analysis::sorted(&s.x, &s.y);
                    let a: f64 = p
                        .windows(2)
                        .map(|w| (w[1].0 - w[0].0) * (w[0].1 + w[1].1) / 2.0)
                        .sum();
                    if !(a.abs() > 0.0 && a.is_finite()) {
                        return Err(fail("its area is zero".into()));
                    }
                    (0.0, a.abs())
                }
            };
            let f = |v: &mut f64| *v = (*v - shift) / scale;
            s.y.iter_mut().for_each(f);
            if let Some(b) = &mut s.base {
                b.iter_mut().for_each(f);
            }
            for e in [&mut s.yerr, &mut s.yerr_lo].into_iter().flatten() {
                e.iter_mut().for_each(|v| *v /= scale.abs());
            }
            let column_on_x = s.kind.x_shows() == XShows::Values;
            if column_on_x {
                normed_kde = true;
            } else {
                let y = &mut self.info[i].yname;
                *y = format!("Normalised {y}");
            }
        }
        Ok(normed_kde)
    }
}

pub(super) fn legend_stats(series: &mut [Series]) -> Result<(), Error> {
    if series
        .iter()
        .any(|s| s.grid.is_some() || s.kind == PlotKind::Polar)
    {
        return Err(Error::new(
            "summary writes N and mean ± sd in the legend or under groups: heatmap, \
             contour and polar plots have neither",
        ));
    }
    for s in series.iter_mut().filter(|s| s.grid.is_none()) {
        s.note = data::Stats::of(&s.y).map(|st| st.legend_text());
    }
    Ok(())
}

pub(super) fn count(spec: &PanelSpec, series: &mut [Series]) -> Result<bool, Error> {
    for s in series.iter_mut().filter(|s| s.kind == PlotKind::Fft) {
        let (fs, vs) = crate::spectrum::spectrum(&s.x, &s.y, spec.fft_scale, spec.fft_window)
            .map_err(|m| Error::new(format!("fft of \"{}\": {m}", s.label)))?;
        s.x = fs;
        s.y = vs;
        s.yerr = None;
        s.xerr = None;
        s.yerr_lo = None;
        s.xerr_lo = None;
    }
    let density = spec.density || series.iter().any(|s| s.kind == PlotKind::Kde);
    histograms(spec, density, series)?;
    for s in series.iter_mut().filter(|s| s.kind == PlotKind::Kde) {
        let (xs, ys) = kde_curve(&s.y, spec.bw, spec.logx).ok_or_else(|| {
            Error::new(format!(
                "kde: \"{}\" needs at least two different values",
                s.label
            ))
        })?;
        s.x = xs;
        s.y = ys;
    }
    Ok(density)
}
