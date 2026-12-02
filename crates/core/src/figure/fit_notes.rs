use super::*;

pub(super) fn baseline_marks(series: &[Series], curves: &[(usize, Vec<f64>)]) -> Vec<Mark> {
    let mut marks = Vec::new();
    for (i, coef) in curves {
        let s = &series[*i];
        if let Some((lo, hi)) = data::finite_range(s.x.iter().copied())
            && hi > lo
        {
            marks.push(Mark::Path {
                points: (0..=100)
                    .map(|k| {
                        let x = lo + (hi - lo) * f64::from(k) / 100.0;
                        (x, crate::analysis::poly(coef, x))
                    })
                    .collect(),
                color: s.color,
                right: s.right,
            });
        }
    }
    marks
}

pub(super) struct FitParts {
    pub(super) reports: Vec<String>,
    pub(super) residuals: Vec<Series>,
    pub(super) zero_lines: Vec<bool>,
    pub(super) stat_notes: Vec<String>,
}

type Fitted = [(usize, fit::Fitted, Vec<f64>)];

type Placed = Vec<(usize, Series)>;

impl PanelBuild {
    pub(super) fn add_fits(&mut self, spec: &PanelSpec) -> Result<FitParts, Error> {
        let Fits {
            mut curves,
            reports,
            strip,
            fitted,
        } = fits(spec, &self.series, &self.info)?;
        if spec.residuals && curves.is_empty() {
            return Err(Error::new(
                "residuals shows how far the points are from a fit: add fit=linear (or another)",
            ));
        }
        if let Some(i) = (0..self.series.len())
            .find(|&i| self.series[i].kind.is_residual() && !fitted.iter().any(|f| f.0 == i))
        {
            return Err(Error::at(
                format!(
                    "{} shows how far each point is from a fit: add fit=linear (or another)",
                    self.series[i].kind.name()
                ),
                spec.layers[self.info[i].layer].file.span.clone(),
            ));
        }
        if spec.resid_hist && !spec.layers.iter().all(|l| l.kind == PlotKind::Resid) {
            return Err(Error::new(
                "hist after the file counts a fit's residuals into a histogram: it goes with \
                 resid (resid FILE x=… y=… fit=linear hist); for a column's histogram start \
                 with hist",
            ));
        }
        let (zero_lines, qq_lines) = self.residual_points(spec, &fitted)?;
        if spec.resid_hist {
            histograms(spec, spec.density, &mut self.series)?;
        }
        curves.retain(|(at, _)| !spec.layers[self.info[*at].layer].kind.is_residual());
        curves.extend(qq_lines);
        curves.sort_by_key(|c| c.0);
        let stat_notes = if spec.fit_stats.is_some() {
            fit_stat_lines(&self.series, &fitted)?
        } else {
            Vec::new()
        };
        for (at, f) in curves.into_iter().rev() {
            self.series.insert(at + 1, f);
        }
        Ok(FitParts {
            reports,
            residuals: strip,
            zero_lines,
            stat_notes,
        })
    }

    fn residual_points(
        &mut self,
        spec: &PanelSpec,
        fitted: &Fitted,
    ) -> Result<(Vec<bool>, Placed), Error> {
        let x_kind = self.x_kind();
        let mut zero_lines: Vec<bool> = Vec::new();
        let mut qq_lines: Placed = Vec::new();
        for (i, _, each) in fitted {
            let i = *i;
            let kind = self.series[i].kind;
            if !kind.is_residual() {
                continue;
            }
            if x_kind != AxisKind::Number {
                return Err(Error::at(
                    format!("{} needs numbers on x (not dates or names)", kind.name()),
                    spec.layers[self.info[i].layer].file.span.clone(),
                ));
            }
            let auto = self.info[i].auto_label;
            let s = &mut self.series[i];
            if auto {
                s.label = format!("{} − fit", s.label);
            }
            let y = &mut self.info[i].yname;
            *y = format!("{y} − fit");
            if kind == PlotKind::Resid && spec.resid_hist {
                s.y = each.iter().copied().filter(|v| v.is_finite()).collect();
                s.x.clear();
                s.yerr = None;
                s.xerr = None;
                s.yerr_lo = None;
                s.xerr_lo = None;
                s.colors.clear();
                s.marker = Marker::None;
                s.kind = PlotKind::Hist;
                continue;
            } else if kind == PlotKind::Resid {
                s.y.clone_from(each);
                if !zero_lines.contains(&s.right) {
                    zero_lines.push(s.right);
                }
            } else {
                let Some((z, v, (a, b))) = crate::analysis::qq(each) else {
                    return Err(Error::at(
                        "qq needs at least 3 residuals",
                        spec.layers[self.info[i].layer].file.span.clone(),
                    ));
                };
                let (z0, z1) = (z[0], z[z.len() - 1]);
                s.x = z;
                s.y = v;
                s.yerr = None;
                s.xerr = None;
                s.yerr_lo = None;
                s.xerr_lo = None;
                s.colors.clear();
                let mut line = Series::new(
                    PlotKind::Line,
                    String::new(),
                    vec![z0, z1],
                    vec![a + b * z0, a + b * z1],
                    s.color,
                );
                line.style = LineStyle::Dashed;
                line.width = s.width * 0.9;
                line.right = s.right;
                line.is_fit = true;
                qq_lines.push((i, line));
            }
            s.kind = PlotKind::Scatter;
        }
        Ok((zero_lines, qq_lines))
    }
}

fn fit_stat_lines(series: &[Series], fitted: &Fitted) -> Result<Vec<String>, Error> {
    if fitted.is_empty() {
        return Err(Error::new(
            "fitstats lists a fit's numbers: add fit=linear (or another)",
        ));
    }
    let mut stat_notes: Vec<String> = Vec::new();
    let many = fitted.len() > 1;
    for (i, f, each) in fitted {
        let r: Vec<f64> = each.iter().copied().filter(|v| v.is_finite()).collect();
        let rmse = (r.iter().map(|v| v * v).sum::<f64>() / r.len().max(1) as f64).sqrt();
        if many {
            let label = series[*i].label.trim_end_matches(" − fit").to_owned();
            stat_notes.push(format!("{label}:"));
        }
        for line in f.stat_lines(rmse) {
            stat_notes.push(if many { format!("  {line}") } else { line });
        }
    }
    Ok(stat_notes)
}

pub(super) fn panel_notes(
    spec: &PanelSpec,
    series: &mut [Series],
    stat_notes: Vec<String>,
    reports: &mut Vec<String>,
) -> Vec<Note> {
    let mut notes = spec.notes.clone();
    notes.extend(stat_notes.into_iter().map(|text| Note {
        text,
        x: f64::NAN,
        y: f64::NAN,
        arrow: false,
        corner: spec.fit_stats,
    }));
    if spec.fit_label != FitLabel::Legend {
        for s in series.iter_mut().filter(|s| s.is_fit) {
            let text = std::mem::take(&mut s.label);
            let (x, y, corner) = match spec.fit_label {
                FitLabel::Corner(c) => (f64::NAN, f64::NAN, Some(c)),
                FitLabel::At(x, y) => (x, y, None),
                _ => continue,
            };
            notes.push(Note {
                text,
                x,
                y,
                arrow: false,
                corner,
            });
        }
    }
    if let Some(kind) = spec.corr {
        correlation_notes(kind, series, &mut notes, reports);
    }
    notes
}

/// The points behind one `corr` value: a series, or all groups of one `by=` layer pooled
/// (each group's own value goes to the Terminal only).
struct CorrSet {
    by_layer: Option<usize>,
    label: String,
    xs: Vec<f64>,
    ys: Vec<f64>,
}

fn correlation_notes(
    kind: Corr,
    series: &[Series],
    notes: &mut Vec<Note>,
    reports: &mut Vec<String>,
) {
    let data: Vec<&Series> = series
        .iter()
        .filter(|s| !s.is_fit && s.grid.is_none() && s.boxes.is_empty())
        .collect();
    let name = match kind {
        Corr::Pearson => "r",
        Corr::Spearman => "r_s",
    };
    let mut sets: Vec<CorrSet> = Vec::new();
    for s in &data {
        if let Some(b) = s.by_layer {
            if let Some((r, n)) = correlation(&s.x, &s.y, kind) {
                reports.push(format!(
                    "{}: {name} = {r:.4} (N = {n})",
                    crate::render::mathtext::plain(&s.label)
                ));
            }
            match sets.iter_mut().find(|e| e.by_layer == Some(b)) {
                Some(e) => {
                    e.xs.extend(&s.x);
                    e.ys.extend(&s.y);
                }
                None => sets.push(CorrSet {
                    by_layer: Some(b),
                    label: "all".into(),
                    xs: s.x.clone(),
                    ys: s.y.clone(),
                }),
            }
        } else {
            sets.push(CorrSet {
                by_layer: None,
                label: s.label.clone(),
                xs: s.x.clone(),
                ys: s.y.clone(),
            });
        }
    }
    let many = sets.len() > 1;
    for set in sets {
        let Some((r, n)) = correlation(&set.xs, &set.ys, kind) else {
            continue;
        };
        let plain = crate::render::mathtext::plain(&set.label);
        let (who, after) = match (set.by_layer, many) {
            (Some(_), false) => (String::new(), " (all)".to_owned()),
            (_, true) => (format!("{plain}: "), String::new()),
            (None, false) => (String::new(), String::new()),
        };
        let value = format!("{r:.2}").replace('-', "\u{2212}");
        reports.push(format!("{who}{name} = {r:.4} (N = {n}){after}"));
        notes.push(Note {
            text: format!("{who}${name} = {value}${after}"),
            x: f64::NAN,
            y: f64::NAN,
            arrow: false,
            corner: Some(LegendPos::Best),
        });
    }
}
