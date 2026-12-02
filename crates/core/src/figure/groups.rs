use super::*;

impl PanelBuild {
    pub(super) fn box_stats(&mut self, spec: &PanelSpec) {
        if self.box_grouped {
            for s in &mut self.series {
                s.boxes = distinct_finite(&s.x)
                    .iter()
                    .filter_map(|g| {
                        let vals: Vec<f64> =
                            s.x.iter()
                                .zip(&s.y)
                                .filter(|(x, _)| *x == g)
                                .map(|(_, y)| *y)
                                .collect();
                        BoxStats::of(*g, &vals).map(|b| with_shape(b, &vals, s.kind, spec.bw))
                    })
                    .collect();
            }
        } else {
            self.categories = self.series.iter().map(|s| s.label.clone()).collect();
            for (k, s) in self.series.iter_mut().enumerate() {
                let (kind, values) = (s.kind, s.y.clone());
                s.boxes = BoxStats::of(k as f64, &values)
                    .map(|b| with_shape(b, &values, kind, spec.bw))
                    .into_iter()
                    .collect();
            }
        }
    }

    pub(super) fn strips_by_column(&mut self) {
        self.categories = self.series.iter().map(|s| s.label.clone()).collect();
        for (k, s) in self.series.iter_mut().enumerate() {
            s.x = vec![k as f64; s.y.len()];
        }
    }

    fn distinct_data(&self) -> impl Iterator<Item = (usize, &Series)> {
        let first_kind = self.series.iter().find(|s| !s.is_fit).map(|s| s.kind);
        self.series
            .iter()
            .enumerate()
            .filter(move |(_, s)| !s.is_fit && Some(s.kind) == first_kind)
    }

    pub(super) fn group_notes(&mut self) -> Vec<String> {
        let categories = &self.categories;
        let mut per_cat: Vec<(usize, Vec<f64>)> = vec![(0, Vec::new()); categories.len()];
        for (k, s) in self.distinct_data() {
            let mut touched = vec![false; categories.len()];
            for (x, y) in s.x.iter().zip(&s.y) {
                let c = if self.box_grouped || s.kind == PlotKind::Strip {
                    x.round() as usize
                } else {
                    k
                };
                if let Some(cat) = per_cat.get_mut(c) {
                    cat.1.push(*y);
                    touched[c] = true;
                }
            }
            for (c, t) in touched.into_iter().enumerate() {
                per_cat[c].0 += usize::from(t);
            }
        }
        if per_cat.iter().any(|(n, _)| *n > 1) {
            return Vec::new();
        }
        for s in &mut self.series {
            s.note = None;
        }
        per_cat
            .iter()
            .map(|(_, v)| {
                data::Stats::of(v).map_or_else(String::new, |st| {
                    format!("N = {}\n{} ± {}", st.n, st.show(st.mean), st.show(st.sd))
                })
            })
            .collect()
    }

    pub(super) fn dodge_strips(&mut self) -> bool {
        let series = &mut self.series;
        let strip_idx = strip_indices(series);
        if strip_idx.len() <= 1 {
            return false;
        }
        let mut seen = vec![0usize; self.categories.len()];
        for &i in &strip_idx {
            let mut here = vec![false; self.categories.len()];
            for x in &series[i].x {
                if let Some(h) = here.get_mut(x.round() as usize) {
                    *h = true;
                }
            }
            for (c, h) in here.into_iter().enumerate() {
                seen[c] += usize::from(h);
            }
        }
        let strip_dodged = seen.iter().any(|n| *n > 1);
        if strip_dodged {
            let each = 0.8 / strip_idx.len() as f64;
            for (j, &i) in strip_idx.iter().enumerate() {
                let shift = -0.4 + each * (j as f64 + 0.5);
                let s = &mut series[i];
                for x in &mut s.x {
                    *x += shift;
                }
                s.spread = each * 0.42;
            }
        }
        strip_dodged
    }

    pub(super) fn strip_colours(&mut self, style: &Style) {
        let backdrop = mix(style.foreground, style.background, 0.55);
        let mut next = 0;
        for (i, s) in self.series.iter_mut().enumerate() {
            if self.info.get(i).is_some_and(|p| p.color_given) || s.is_fit {
                continue;
            }
            if s.kind == PlotKind::Strip {
                s.color = style.palette[next % style.palette.len()];
                next += 1;
            } else {
                s.color = backdrop;
            }
        }
    }

    pub(super) fn highlight(
        &mut self,
        h: &Spanned<Vec<String>>,
        style: &Style,
    ) -> Result<Vec<usize>, Error> {
        let (series, categories) = (&mut self.series, &self.categories);
        let grey = mix(style.foreground, style.background, 0.68);
        let known: Vec<String> = series
            .iter()
            .map(|s| crate::render::mathtext::plain(&s.label).trim().to_owned())
            .chain(categories.iter().cloned())
            .collect();
        let names = split_names(&h.value, &known);
        let wanted = |name: &str| {
            let name = crate::render::mathtext::plain(name);
            names.iter().any(|w| w.eq_ignore_ascii_case(name.trim()))
        };
        let series_hit: Vec<bool> = series
            .iter()
            .map(|s| !s.is_fit && s.grid.is_none() && wanted(&s.label))
            .collect();
        let cat_hit: Vec<bool> = categories.iter().map(|c| wanted(c)).collect();
        for name in &names {
            if !known.iter().any(|n| n.eq_ignore_ascii_case(name)) {
                let names: Vec<String> = if categories.is_empty() {
                    series
                        .iter()
                        .map(|s| crate::render::mathtext::plain(&s.label))
                        .collect()
                } else {
                    categories.clone()
                };
                return Err(Error::at(
                    format!(
                        "highlight: no bar or group \"{name}\"{} (there are: {})",
                        name_hint(name, &names),
                        names.join(", ")
                    ),
                    h.span.clone(),
                ));
            }
        }
        let bold_categories = (0..categories.len()).filter(|&c| cat_hit[c]).collect();
        if series_hit.iter().any(|h| *h) {
            let mut next = 0;
            for (i, s) in series.iter_mut().enumerate() {
                if s.is_fit || s.grid.is_some() {
                    continue;
                }
                if series_hit[i] {
                    if !self.info.get(i).is_some_and(|p| p.color_given) {
                        s.color = style.palette[next % style.palette.len()];
                    }
                    next += 1;
                } else {
                    s.color = grey;
                }
            }
        } else {
            let at = |x: f64| cat_hit.get(x.round() as usize).copied().unwrap_or(false);
            for s in series.iter_mut().filter(|s| !s.is_fit && s.grid.is_none()) {
                s.colors = if s.boxes.is_empty() {
                    s.x.iter()
                        .map(|x| if at(*x) { s.color } else { grey })
                        .collect()
                } else {
                    s.boxes
                        .iter()
                        .map(|b| if at(b.pos) { s.color } else { grey })
                        .collect()
                };
            }
        }
        Ok(bold_categories)
    }

    pub(super) fn group_levels(
        &self,
        spec: &PanelSpec,
        style: &Style,
        strip_dodged: bool,
    ) -> Result<(Vec<Mark>, Vec<String>), Error> {
        let (series, categories) = (&self.series, &self.categories);
        let strip_idx = strip_indices(series);
        let mut levels: Vec<Mark> = Vec::new();
        let mut mean_reports: Vec<String> = Vec::new();
        for (m, median) in [(&spec.mean, false), (&spec.median, true)] {
            let Some(m) = m else {
                continue;
            };
            if !self.has_strip {
                return Err(Error::at(
                    if median {
                        "median draws a line at each group's median on strip plots (box plots \
                         show it already)"
                    } else {
                        "mean draws a line at each group's mean on strip plots (box plots show \
                         the median)"
                    },
                    m.span.clone(),
                ));
            }
            for &i in &strip_idx {
                let s = &series[i];
                for x in distinct_finite(&s.x) {
                    let v: Vec<f64> =
                        s.x.iter()
                            .zip(&s.y)
                            .filter(|(a, b)| **a == x && b.is_finite())
                            .map(|(_, b)| *b)
                            .collect();
                    let Some(st) = data::Stats::of(&v) else {
                        continue;
                    };
                    let half = s.spread * 0.9;
                    let at = if median { st.median } else { st.mean };
                    levels.push(Mark::Level {
                        from: (x - half, at),
                        to: (x + half, at),
                        color: style.foreground,
                        label: (m.value == MeanMark::Label).then(|| st.show(at)),
                        dashed: median,
                    });
                    let cat = categories
                        .get(x.round() as usize)
                        .cloned()
                        .unwrap_or_default();
                    let group = if strip_dodged {
                        format!("{} · {cat}", s.label)
                    } else {
                        cat
                    };
                    let group = crate::render::mathtext::plain(&group);
                    mean_reports.push(match BoxStats::of(0.0, &v) {
                        Some(b) if median => format!(
                            "{group}: median = {} (Q1–Q3 {} to {}, N = {})",
                            st.show(st.median),
                            st.show(b.q1),
                            st.show(b.q3),
                            st.n
                        ),
                        _ => format!(
                            "{group}: mean = {} ± {} (sd, N = {})",
                            st.show(st.mean),
                            st.show(st.sd),
                            st.n
                        ),
                    });
                }
            }
        }
        Ok((levels, mean_reports))
    }
}

fn distinct_finite(v: &[f64]) -> Vec<f64> {
    let mut v: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    v.sort_by(f64::total_cmp);
    v.dedup();
    v
}

fn strip_indices(series: &[Series]) -> Vec<usize> {
    (0..series.len())
        .filter(|&i| series[i].kind == PlotKind::Strip)
        .collect()
}
