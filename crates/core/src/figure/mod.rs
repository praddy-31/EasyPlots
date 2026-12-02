use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::Error;
use crate::colormap::Colormap;
use crate::config::{Config, expand_tilde};
use crate::data::{self, ColumnData, ColumnKind, ReadOptions, Table};
use crate::error::suggestion;
use crate::spec::*;
use crate::style::Style;
use crate::{expr, filter, fit};

mod axes;
mod columns;
mod fit_notes;
mod fitting;
mod groups;
mod layers;
mod multivariate;
mod shaping;
mod univariate;
use axes::*;
pub use columns::*;
use fit_notes::*;
pub use fitting::*;
use layers::*;
use multivariate::*;
use shaping::*;
use univariate::*;

#[derive(Debug, Clone)]
pub struct Figure {
    /// The fits' numbers (parameters ± standard errors, R², N), for the Terminal.
    pub fit_reports: Vec<String>,
    /// Relative row heights (empty: all the same); a residuals strip is a short row.
    pub row_weights: Vec<f64>,
    /// Relative column widths (empty: all the same), from `--widths=`.
    pub col_weights: Vec<f64>,
    /// One legend for all panels, on this side of the figure (`--legend=`, or by default
    /// for several panels).
    pub shared_legend: Option<SharedLegend>,
    /// Which panels' entries it holds (empty: every panel's). The automatic one takes
    /// only the panels that would have shown a legend themselves.
    pub shared_from: Vec<bool>,
    /// Size in points.
    pub width: f64,
    pub height: f64,
    pub panels: Vec<Panel>,
    /// Panel rows and columns.
    pub grid: (usize, usize),
    pub sharex: bool,
    pub sharey: bool,
    pub suptitle: Option<String>,
    pub letters: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisKind {
    Number,
    Date,
    Category,
}

#[derive(Debug, Clone)]
pub struct Panel {
    pub title: Option<String>,
    pub xlabel: Option<String>,
    pub ylabel: Option<String>,
    pub xaxis: AxisKind,
    /// Category names when `xaxis` is `Category` (x values are their positions).
    pub categories: Vec<String>,
    pub series: Vec<Series>,
    pub xlim: (Option<f64>, Option<f64>),
    pub ylim: (Option<f64>, Option<f64>),
    /// Tick steps chosen with `xlim=0:100:20` (None: automatic).
    pub xstep: Option<f64>,
    pub ystep: Option<f64>,
    pub y2step: Option<f64>,
    /// Reference lines and shaded regions (`hline=`, `vline=`, `span=`, `yspan=`).
    pub hlines: Vec<f64>,
    pub vlines: Vec<f64>,
    pub spans: Vec<(f64, f64)>,
    pub yspans: Vec<(f64, f64)>,
    /// `hline2=` / `yspan2=` with `axis=right` columns: in right-axis units (with `y2=`
    /// they are turned into left-axis units instead; `vline2=` always into bottom units).
    pub hlines2: Vec<f64>,
    pub yspans2: Vec<(f64, f64)>,
    /// `rect=`, `circle=`, `segment=`.
    pub shapes: Vec<Shape>,
    /// What `peaks`, `dips`, `onset` and `area=` found, drawn in each series' colour.
    pub marks: Vec<Mark>,
    pub ref_labels: Vec<RefLabel>,
    pub notes: Vec<Note>,
    /// A second x axis along the top (`x2=`), in other units of the same x.
    pub x2: Option<TopAxis>,
    /// A right-hand y axis in other units of the left (`y2=`); its label is `y2label`.
    pub y2conv: Option<TopAxis>,
    /// `inset=5:8`: a zoomed copy of that x range inside the plot.
    pub inset: Option<Inset>,
    pub legend: LegendPos,
    /// The fits' numbers, for the Terminal (gathered into `Figure::fit_reports`).
    pub fit_reports: Vec<String>,
    /// `residuals`: each data point's distance from its fit, for the strip below.
    pub residuals: Vec<Series>,
    /// This panel is the residuals strip of the panel before it (same x axis).
    pub residual_of_prev: bool,
    /// Hints for the plot advisor that only building the panel can see (error bars from
    /// two values after stat=); shown under the preview, never drawn.
    pub hints: Vec<String>,
    pub grid: bool,
    /// `grid=x` / `grid=y`: only one axis's lines.
    pub grid_axis: Option<GridLines>,
    pub logx: bool,
    pub logy: bool,
    /// The right-hand y axis is logarithmic (`logy2`).
    pub logy2: bool,
    /// Colour each y axis like its curve when it has just one (`axiscolor=off` stops it).
    pub axis_color: bool,
    /// The right-hand y axis (for `axis=right` series).
    pub y2label: Option<String>,
    pub y2lim: (Option<f64>, Option<f64>),
    /// Bars and areas are stacked (their `base` is filled in).
    pub stacked: bool,
    /// Box plots of several columns side by side in each group (`box f x=group y=a,b`).
    pub box_grouped: bool,
    /// Category names on the y axis (heatmap rows), at positions 0, 1, 2… from the bottom.
    pub ycategories: Vec<String>,
    /// Heatmaps and contours: the colour map, the value range it spans, the colour bar
    /// label, and the contour levels.
    pub cmap: Colormap,
    pub zrange: (f64, f64),
    pub zlabel: Option<String>,
    pub levels: Vec<f64>,
    pub filled: bool,
    pub values: bool,
    /// How `values` writes its numbers (None: up to three significant figures).
    pub values_format: Option<NumberFormat>,
    /// A round plot (angle and radius); angles in degrees unless `radians`.
    pub polar: bool,
    pub radians: bool,
    /// `horizontal`: the data is kept upright here (categories on x) and turned on its
    /// side when drawn; labels, limits and reference lines are as seen on the page.
    pub horizontal: bool,
    /// Categories written in bold (`highlight=`).
    pub bold_categories: Vec<usize>,
    /// `stats` on box, violin and strip plots: lines written under each category's name
    /// (N, then mean ± sd); empty when not asked for.
    pub cat_notes: Vec<String>,
    /// Strips spread at random (`jitter`) instead of as a beeswarm.
    pub jitter: bool,
    /// `ybreak=20:80`: this range of the (left, linear) y axis is squeezed into a small
    /// gap with break marks, so data far apart keeps its detail.
    pub ybreak: Option<(f64, f64)>,
}

impl Panel {
    pub fn has_right_axis(&self) -> bool {
        self.series.iter().any(|s| s.right)
    }

    /// Whether a colour bar is drawn (heatmaps, contours, points coloured with `c=`).
    pub fn has_colorbar(&self) -> bool {
        self.series
            .iter()
            .any(|s| s.grid.is_some() || s.cvalues.is_some())
    }
}

#[derive(Debug, Clone)]
pub struct Series {
    pub kind: PlotKind,
    pub label: String,
    /// A second, smaller line under the label in the legend (`stats`).
    pub note: Option<String>,
    /// For histograms: the bin edges (one more than `y`).
    pub x: Vec<f64>,
    /// For histograms: the bar heights (counts or density).
    pub y: Vec<f64>,
    pub color: Color,
    pub style: LineStyle,
    pub width: f64,
    /// Markers to draw (`Marker::None` for a plain line).
    pub marker: Marker,
    pub alpha: f64,
    /// `alpha=` was written. Filled shapes that are see-through by default (boxes,
    /// violins, areas, bands) then take `alpha` as it stands, so `alpha=1` is solid.
    pub alpha_set: bool,
    /// Error bar half-lengths, one per point.
    pub yerr: Option<Vec<f64>>,
    pub xerr: Option<Vec<f64>>,
    /// The downward (leftward) lengths when a bar isn't the same both ways (quartiles
    /// around a median); `yerr` / `xerr` are then the upward ones.
    pub yerr_lo: Option<Vec<f64>>,
    pub xerr_lo: Option<Vec<f64>>,
    /// Draw `yerr` as a shaded band around the line (`band`) instead of bars.
    pub band: bool,
    /// The lower edge per point: areas between two columns, and anything stacked.
    pub base: Option<Vec<f64>>,
    /// Measured on the right-hand y axis.
    pub right: bool,
    pub step: StepWhere,
    /// Box plots: one box per group.
    pub boxes: Vec<BoxStats>,
    /// A fitted curve rather than data.
    pub is_fit: bool,
    /// The fit itself (on a fitted curve), so ⌘⇧C can give its value at each data x.
    pub fitted: Option<Box<crate::fit::Fitted>>,
    /// Heatmaps and contours: the values on a grid.
    pub grid: Option<Grid>,
    /// A colour per bar or box (`highlight=`); empty: all in `color`.
    pub colors: Vec<Color>,
    /// Strips: how far (in category widths) dots may spread either side of their x.
    pub spread: f64,
    /// The `by=` layer this series is a group of (where `by=` was written), so `corr`
    /// can take the groups together.
    pub by_layer: Option<usize>,
    /// `c=`: a value per point, drawn as its colour on the panel's colour map.
    pub cvalues: Option<Vec<f64>>,
}

impl Series {
    /// Point `i`'s vertical error bar as (down, up) lengths.
    pub fn yerr_at(&self, i: usize) -> Option<(f64, f64)> {
        let up = *self.yerr.as_ref()?.get(i)?;
        let down = self.yerr_lo.as_ref().and_then(|l| l.get(i)).copied();
        Some((down.unwrap_or(up), up))
    }

    /// Point `i`'s horizontal error bar as (left, right) lengths.
    pub fn xerr_at(&self, i: usize) -> Option<(f64, f64)> {
        let up = *self.xerr.as_ref()?.get(i)?;
        let down = self.xerr_lo.as_ref().and_then(|l| l.get(i)).copied();
        Some((down.unwrap_or(up), up))
    }
}

/// Something read off a curve, drawn in the curve's colour on its own y axis.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// A ring at a point with a label beside it (a peak, a dip, an onset).
    Point {
        x: f64,
        y: f64,
        label: String,
        color: Color,
        right: bool,
    },
    /// A thin dashed line (an onset's baseline and tangent).
    Line {
        from: (f64, f64),
        to: (f64, f64),
        color: Color,
        right: bool,
    },
    /// A thin dashed curve through these points (a fitted baseline, `showbaseline`).
    Path {
        points: Vec<(f64, f64)>,
        color: Color,
        right: bool,
    },
    /// A short line across a group at its mean (`mean`, solid) or median (`median`,
    /// dashed), with the value beside it (`mean=label`).
    Level {
        from: (f64, f64),
        to: (f64, f64),
        color: Color,
        label: Option<String>,
        dashed: bool,
    },
    /// The area under part of a curve, shaded down to y = 0 (`area=`).
    Fill {
        outline: Vec<(f64, f64)>,
        color: Color,
        right: bool,
    },
}

/// Values on a grid: `z[j * xs.len() + i]` is the value at (`xs[i]`, `ys[j]`). For heatmaps
/// the positions are cell numbers (0, 1, 2…); for contours real coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub z: Vec<f64>,
}

impl Grid {
    pub fn at(&self, i: usize, j: usize) -> f64 {
        self.z[j * self.xs.len() + i]
    }
}

impl Series {
    fn new(kind: PlotKind, label: String, x: Vec<f64>, y: Vec<f64>, color: Color) -> Series {
        Series {
            kind,
            label,
            note: None,
            x,
            y,
            color,
            style: LineStyle::Solid,
            width: 1.0,
            marker: Marker::None,
            alpha: 1.0,
            alpha_set: false,
            yerr: None,
            xerr: None,
            yerr_lo: None,
            xerr_lo: None,
            band: false,
            base: None,
            right: false,
            step: StepWhere::Post,
            boxes: Vec::new(),
            is_fit: false,
            grid: None,
            colors: Vec::new(),
            spread: 0.35,
            by_layer: None,
            cvalues: None,
            fitted: None,
        }
    }

    /// The colour of bar or box `i`.
    pub fn color_at(&self, i: usize) -> Color {
        self.colors.get(i).copied().unwrap_or(self.color)
    }
}

/// One box of a box plot: the middle half of the values (`q1`…`q3`) with the median,
/// whiskers to the furthest values within 1.5 box heights, and the values beyond.
#[derive(Debug, Clone, PartialEq)]
pub struct BoxStats {
    /// Position on the x axis (the group's category number).
    pub pos: f64,
    pub q1: f64,
    pub median: f64,
    pub q3: f64,
    pub low: f64,
    pub high: f64,
    pub outliers: Vec<f64>,
    /// Violins: (value, density) pairs along the values, from low to high.
    pub shape: Vec<(f64, f64)>,
}

impl BoxStats {
    pub fn of(pos: f64, values: &[f64]) -> Option<BoxStats> {
        let mut v: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
        if v.is_empty() {
            return None;
        }
        v.sort_by(f64::total_cmp);
        let q = |p: f64| {
            let at = p * (v.len() - 1) as f64;
            let (i, f) = (at.floor() as usize, at.fract());
            if i + 1 < v.len() {
                v[i] + (v[i + 1] - v[i]) * f
            } else {
                v[i]
            }
        };
        let (q1, median, q3) = (q(0.25), q(0.5), q(0.75));
        let reach = 1.5 * (q3 - q1);
        let inside = |x: &&f64| **x >= q1 - reach && **x <= q3 + reach;
        let low = v.iter().find(inside).copied().unwrap_or(q1);
        let high = v.iter().rev().find(inside).copied().unwrap_or(q3);
        let outliers = v.iter().copied().filter(|x| !inside(&x)).collect();
        Some(BoxStats {
            pos,
            q1,
            median,
            q3,
            low,
            high,
            outliers,
            shape: Vec::new(),
        })
    }
}

type CachedTable = (Option<SystemTime>, u64, Arc<Table>);

#[derive(Default)]
pub struct DataCache {
    tables: HashMap<(PathBuf, ReadOptions), CachedTable>,
}

impl DataCache {
    pub fn get(&mut self, path: &Path) -> Result<Arc<Table>, Error> {
        self.get_with(path, &ReadOptions::default())
    }

    /// The table read with `opts` (`skiplines=`, `sheet=`); each way of reading is kept apart.
    pub fn get_with(&mut self, path: &Path, opts: &ReadOptions) -> Result<Arc<Table>, Error> {
        let meta = std::fs::metadata(path).ok();
        let modified = meta.as_ref().and_then(|m| m.modified().ok());
        let len = meta.as_ref().map_or(0, |m| m.len());
        let key = (path.to_path_buf(), opts.clone());
        if let Some((m, l, table)) = self.tables.get(&key)
            && *m == modified
            && *l == len
            && modified.is_some()
        {
            return Ok(table.clone());
        }
        let table = Arc::new(data::load(path, opts)?);
        self.tables.insert(key, (modified, len, table.clone()));
        Ok(table)
    }
}

/// Where relative file names are looked up.
pub struct Lookup<'a> {
    /// The terminal's current folder (None in the app).
    pub cwd: Option<&'a Path>,
    pub data_dir: PathBuf,
}

impl<'a> Lookup<'a> {
    pub fn new(config: &Config, cwd: Option<&'a Path>) -> Self {
        Lookup {
            cwd,
            data_dir: config.data_dir(),
        }
    }

    fn folders(&self) -> Vec<&Path> {
        self.cwd
            .into_iter()
            .chain(std::iter::once(self.data_dir.as_path()))
            .collect()
    }

    /// `run_*.csv`: one layer per matching file (sorted by name), each like the original.
    /// Names without `*` or `?` stay as they are.
    pub fn expand_patterns(&self, layers: &[LayerSpec]) -> Result<Vec<LayerSpec>, Error> {
        let mut out = Vec::new();
        for layer in layers {
            if !layer.file.value.contains(['*', '?']) {
                out.push(layer.clone());
                continue;
            }
            let files = self.matching(&layer.file.value);
            if files.is_empty() {
                return Err(Error::at(
                    format!("no CSV files match {}", layer.file.value),
                    layer.file.span.clone(),
                ));
            }
            out.extend(one_layer_per_file(layer, files));
        }
        Ok(out)
    }

    /// The folder a typed name means (`runs`, `runs/`), if it is one.
    pub fn folder(&self, name: &str) -> Option<PathBuf> {
        if name.contains(['*', '?']) || crate::demo::resolve(name).is_some() {
            return None;
        }
        let typed = expand_tilde(name);
        let tries: Vec<PathBuf> = if typed.is_absolute() {
            vec![typed]
        } else {
            self.folders().iter().map(|f| f.join(&typed)).collect()
        };
        if tries
            .iter()
            .any(|p| p.is_file() || p.with_extension("csv").is_file())
        {
            return None;
        }
        tries.into_iter().find(|p| p.is_dir())
    }

    /// A folder in place of a file gives one panel per data file in it (sorted by name),
    /// each titled with its file's name: `line runs/ x=t y=temp` is a grid of every run.
    /// Other panels stay as they are.
    pub fn expand_folders(&self, spec: &PlotSpec) -> Result<PlotSpec, Error> {
        const MAX_PANELS: usize = 36;
        let mut out = spec.clone();
        out.panels.clear();
        for p in &spec.panels {
            let folder = p
                .layers
                .iter()
                .find_map(|l| self.folder(&l.file.value).map(|dir| (dir, l.file.clone())));
            let Some((dir, typed)) = folder else {
                out.panels.push(p.clone());
                continue;
            };
            let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|e| e.path())
                        .filter(|f| f.is_file() && crate::search::is_table_file(f))
                        .collect()
                })
                .unwrap_or_default();
            files.sort();
            if files.is_empty() {
                return Err(Error::at(
                    format!(
                        "{} is a folder with no data files in it (CSV, TSV or workbooks)",
                        typed.value
                    ),
                    typed.span,
                ));
            }
            // stat= averages a folder's files as layers of one panel.
            if p.layers
                .iter()
                .any(|l| l.file.value == typed.value && l.stat.is_some())
            {
                let mut panel = p.clone();
                panel.layers = p
                    .layers
                    .iter()
                    .flat_map(|l| {
                        if l.file.value == typed.value {
                            one_layer_per_file(l, files.clone())
                        } else {
                            vec![l.clone()]
                        }
                    })
                    .collect();
                out.panels.push(panel);
                continue;
            }
            if files.len() > MAX_PANELS {
                return Err(Error::at(
                    format!(
                        "{} holds {} data files; a grid shows up to {MAX_PANELS}. Narrow it \
                         with a pattern, e.g. {}/run_1*.csv",
                        typed.value,
                        files.len(),
                        typed.value.trim_end_matches('/')
                    ),
                    typed.span,
                ));
            }
            for file in files {
                let mut panel = p.clone();
                for l in &mut panel.layers {
                    if l.file.value == typed.value {
                        l.file.value = file.display().to_string();
                    }
                }
                let stem = file
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                panel.title = Some(match &p.title {
                    Some(t) if !t.is_empty() => format!("{t}: {stem}"),
                    _ => stem,
                });
                out.panels.push(panel);
            }
        }
        Ok(out)
    }

    /// The first file a pattern like `run_*.csv` matches (None for plain names).
    pub fn first_match(&self, pattern: &str) -> Option<PathBuf> {
        if !pattern.contains(['*', '?']) {
            return None;
        }
        self.matching(pattern).into_iter().next()
    }

    /// Files matching a pattern like `lab/run_*.csv` (`*` any text, `?` one character;
    /// case doesn't matter), in the first folder (terminal folder, then data folder) that
    /// has any. A name without wildcards matches just that file. Also behind
    /// `easyplots --each`.
    pub fn matching(&self, pattern: &str) -> Vec<PathBuf> {
        let typed = expand_tilde(pattern);
        let (dir, name) = match (typed.parent(), typed.file_name()) {
            (Some(d), Some(n)) => (d.to_path_buf(), n.to_string_lossy().into_owned()),
            _ => return Vec::new(),
        };
        let bases: Vec<PathBuf> = if typed.is_absolute() {
            vec![dir]
        } else {
            self.folders().iter().map(|f| f.join(&dir)).collect()
        };
        for base in bases {
            let Ok(entries) = std::fs::read_dir(&base) else {
                continue;
            };
            let mut found: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_file()
                        && p.file_name().is_some_and(|n| {
                            wildcard(&name.to_lowercase(), &n.to_string_lossy().to_lowercase())
                        })
                })
                .collect();
            if !found.is_empty() {
                found.sort();
                return found;
            }
        }
        Vec::new()
    }

    /// Find a CSV by the name typed in the command.
    pub fn resolve(&self, name: &Spanned<String>) -> Result<PathBuf, Error> {
        if let Some(demo) = crate::demo::resolve(&name.value) {
            return Ok(PathBuf::from(demo));
        }
        let typed = expand_tilde(&name.value);
        let mut tries: Vec<PathBuf> = Vec::new();
        if typed.is_absolute() {
            tries.push(typed.clone());
        } else {
            for folder in self.folders() {
                tries.push(folder.join(&typed));
            }
        }
        if typed.extension().is_none() {
            let with_ext: Vec<PathBuf> = tries.iter().map(|p| p.with_extension("csv")).collect();
            tries.extend(with_ext);
        }
        if let Some(found) = tries.iter().find(|p| p.is_file()) {
            return Ok(found.clone());
        }

        let mut known: Vec<String> = Vec::new();
        for folder in self.folders() {
            if let Ok(entries) = std::fs::read_dir(folder) {
                known.extend(entries.flatten().filter_map(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    n.to_ascii_lowercase().ends_with(".csv").then_some(n)
                }));
            }
        }
        let places = if typed.is_absolute() {
            String::new()
        } else {
            let names: Vec<String> = self
                .folders()
                .iter()
                .map(|f| f.display().to_string())
                .collect();
            format!(" (looked in {})", names.join(" and "))
        };
        Err(Error::at(
            format!(
                "file not found: {}{places}{}",
                name.value,
                suggestion(&name.value, known.iter().map(String::as_str))
            ),
            name.span.clone(),
        ))
    }
}

fn one_layer_per_file(layer: &LayerSpec, files: Vec<PathBuf>) -> Vec<LayerSpec> {
    let mut out = Vec::new();
    for (i, path) in files.into_iter().enumerate() {
        let mut l = layer.clone();
        if l.y.len() == 1 {
            fn nth<T: Clone>(v: &mut Vec<T>, i: usize) {
                if v.len() > 1 {
                    *v = v.get(i).cloned().into_iter().collect();
                }
            }
            nth(&mut l.label, i);
            nth(&mut l.color, i);
            nth(&mut l.style, i);
            nth(&mut l.marker, i);
            nth(&mut l.right, i);
        }
        if l.label.is_empty() && l.y.len() == 1 {
            l.label = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .into_iter()
                .collect();
        }
        l.file.value = path.display().to_string();
        out.push(l);
    }
    out
}

/// Does `name` fit `pattern`, where `*` stands for any text and `?` for one character?
pub fn wildcard(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let mut matched = vec![false; n.len() + 1];
    matched[0] = true;
    for c in p {
        if c == '*' {
            for j in 1..=n.len() {
                matched[j] = matched[j] || matched[j - 1];
            }
        } else {
            for j in (1..=n.len()).rev() {
                matched[j] = matched[j - 1] && (c == '?' || c == n[j - 1]);
            }
            matched[0] = false;
        }
    }
    matched[n.len()]
}

/// A top x axis: the bottom axis's values through a formula of `x` (or a right y axis:
/// the left one's through a formula of `y`).
#[derive(Debug, Clone)]
pub struct TopAxis {
    pub expr: expr::Expr,
    /// The formula's variable: `x` or `y`.
    pub var: &'static str,
    pub label: Option<String>,
    /// The x column's name, usable in the formula as well as `x`.
    pub alias: Option<String>,
}

impl TopAxis {
    /// The top axis's values at these bottom-axis values.
    pub fn values(&self, xs: &[f64]) -> Result<Vec<f64>, String> {
        let column = |name: &str| data::Column {
            name: name.to_owned(),
            data: ColumnData::Number(xs.to_vec()),
        };
        let mut columns = vec![column(self.var)];
        if let Some(a) = self.alias.as_deref().filter(|a| *a != self.var) {
            columns.push(column(a));
        }
        let table = Table {
            path: PathBuf::from("x2"),
            columns,
            rows: xs.len(),
            delimiter: b',',
            decimal_comma: false,
        };
        self.expr.eval(&table)
    }

    /// The bottom-axis value where the top axis reads `v`, between `lo` and `hi` (found by
    /// halving the interval; the formula keeps rising or falling there).
    pub fn inverse(&self, v: f64, lo: f64, hi: f64) -> Option<f64> {
        let f = |x: f64| self.values(&[x]).ok().and_then(|r| r.first().copied());
        let (mut a, mut b) = (lo, hi);
        let (fa, fb) = (f(a)?, f(b)?);
        if !((fa <= v && v <= fb) || (fb <= v && v <= fa)) {
            return None;
        }
        let rising = fb > fa;
        for _ in 0..60 {
            let m = (a + b) / 2.0;
            let fm = f(m)?;
            if (fm < v) == rising {
                a = m;
            } else {
                b = m;
            }
        }
        Some((a + b) / 2.0)
    }
}

/// Settings that apply to the whole figure, after combining the command and config.
pub struct FigureSettings {
    pub width: f64,
    pub height: f64,
    pub style: Style,
    pub default_legend: LegendPos,
}

/// Rows and columns for `n` panels without `--grid`: side by side up to three, then a
/// near-square grid; stacked in one column with `--sharex` (time series one above another).
pub fn auto_grid(n: usize, sharex: bool) -> (usize, usize) {
    match n {
        0 | 1 => (1, 1),
        _ if sharex => (n, 1),
        2 | 3 => (1, n),
        4 => (2, 2),
        _ => {
            let cols = (n as f64).sqrt().ceil() as usize;
            (n.div_ceil(cols), cols)
        }
    }
}

pub fn build(
    spec: &PlotSpec,
    settings: &FigureSettings,
    lookup: &Lookup,
    cache: &mut DataCache,
) -> Result<Figure, Error> {
    let spec = &lookup.expand_folders(spec)?;
    let panels = spec
        .panels
        .iter()
        .map(|p| {
            let mut p = p.clone();
            p.layers = lookup.expand_patterns(&p.layers)?;
            let p = split_groups(&p, lookup, cache)?;
            match summarise(&p, lookup, cache)? {
                Some(s) => {
                    let mut panel = build_panel(&s.spec, settings, lookup, cache, Some(s.table))?;
                    panel.hints = s.hints;
                    if !s.notes.is_empty() && panel.categories.len() == s.notes.len() {
                        panel.cat_notes = s.notes;
                    }
                    Ok(panel)
                }
                None => build_panel(&p, settings, lookup, cache, None),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let f = &spec.figure;
    for (on, axis) in [(f.sharex, "x"), (f.sharey, "y")] {
        if on && panels.len() > 1 && panels.iter().any(|p| p.horizontal) {
            return Err(Error::new(format!(
                "--share{axis} doesn't work with horizontal panels yet"
            )));
        }
        if on && panels.len() > 1 {
            let kinds: Vec<AxisKind> = panels
                .iter()
                .map(|p| {
                    if axis == "x" {
                        p.xaxis
                    } else {
                        AxisKind::Number
                    }
                })
                .collect();
            if kinds.iter().any(|k| *k != kinds[0]) || kinds[0] == AxisKind::Category {
                return Err(Error::new(format!(
                    "--share{axis} needs the same kind of {axis} axis (numbers or dates) in every panel"
                )));
            }
        }
    }
    let (panels, row_weights, grid) = if panels.iter().any(|p| !p.residuals.is_empty()) {
        let mut out = Vec::new();
        let mut weights = Vec::new();
        for p in panels {
            let strip = (!p.residuals.is_empty()).then(|| residual_panel(&p));
            out.push(p);
            weights.push(3.0);
            if let Some(r) = strip {
                out.push(r);
                weights.push(1.2);
            }
        }
        let n = out.len();
        (out, weights, Some((n, 1)))
    } else {
        (panels, Vec::new(), None)
    };
    let strips = grid.is_some();
    let grid = grid.unwrap_or_else(|| f.grid.unwrap_or_else(|| auto_grid(panels.len(), f.sharex)));
    for (name, sizes, n, what) in [
        ("widths", &f.widths, grid.1, "column"),
        ("heights", &f.heights, grid.0, "row"),
    ] {
        if !sizes.is_empty() && sizes.len() != n {
            return Err(Error::new(format!(
                "--{name} has {} value{} but the layout has {n} {what}{}: one size per {what} \
                 (--layout=ROWSxCOLUMNS sets the layout)",
                sizes.len(),
                if sizes.len() == 1 { "" } else { "s" },
                if n == 1 { "" } else { "s" },
            )));
        }
    }
    if strips && !f.heights.is_empty() {
        return Err(Error::new(
            "--heights can't be combined with residuals strips (they set the row heights)",
        ));
    }
    let row_weights = if f.heights.is_empty() {
        row_weights
    } else {
        f.heights.clone()
    };
    let mut panels = panels;
    let (shared_legend, shared_from) = shared_legend_for(spec, &panels, grid.1, strips);
    if shared_legend.is_some() {
        for p in &mut panels {
            p.legend = LegendPos::Off;
        }
    }
    Ok(Figure {
        fit_reports: panels.iter().flat_map(|p| p.fit_reports.clone()).collect(),
        row_weights,
        col_weights: f.widths.clone(),
        shared_legend,
        shared_from,
        width: settings.width,
        height: settings.height,
        grid,
        panels,
        sharex: f.sharex,
        sharey: f.sharey,
        suptitle: f.suptitle.clone(),
        letters: f.letters,
    })
}

/// The figure's one legend and the panels it stands for (empty when `--legend=` asked for
/// it). By default it replaces the panels' own legends when they all list the same entries:
/// a merged legend couldn't say which entry is in which panel.
fn shared_legend_for(
    spec: &PlotSpec,
    panels: &[Panel],
    columns: usize,
    strips: bool,
) -> (Option<SharedLegend>, Vec<bool>) {
    match spec.figure.legend {
        Some(SharedLegend::Panels) => return (None, Vec::new()),
        Some(side) => return (Some(side), Vec::new()),
        None => {}
    }
    let has: Vec<bool> = panels.iter().map(|p| p.legend != LegendPos::Off).collect();
    let set_by_a_panel = spec.panels.iter().any(|p| p.legend.is_some());
    let by_default = spec.panels.len() > 1
        && !set_by_a_panel
        && !strips
        && same_entries(panels, &has)
        && several_or_in_top_row(&has, columns);
    if by_default {
        (Some(SharedLegend::Top), has)
    } else {
        (None, Vec::new())
    }
}

/// A lone legend is drawn above its own panel, so that panel must be in the top row.
fn several_or_in_top_row(has: &[bool], columns: usize) -> bool {
    has.iter().filter(|h| **h).count() > 1
        || has.iter().position(|h| *h).is_some_and(|i| i < columns)
}

fn same_entries(panels: &[Panel], has: &[bool]) -> bool {
    let labels = |p: &Panel| -> Vec<String> {
        let mut l: Vec<String> = p
            .series
            .iter()
            .filter(|s| s.grid.is_none() && !s.label.is_empty())
            .map(|s| s.label.clone())
            .collect();
        l.sort();
        l.dedup();
        l
    };
    let mut sets = panels
        .iter()
        .zip(has)
        .filter(|(_, h)| **h)
        .map(|(p, _)| labels(p));
    match sets.next() {
        Some(first) => sets.all(|s| s == first),
        None => false,
    }
}

enum XValues {
    Index,
    Column(usize),
    Calc(Vec<f64>),
}

enum Col {
    Index(usize),
    Calc { name: String, values: Vec<f64> },
}

struct Pending {
    layer: usize,
    right: bool,
    auto_label: bool,
    stem: String,
    filter: Option<String>,
    yname: String,
    color_given: bool,
}

#[derive(Default)]
struct PanelBuild {
    series: Vec<Series>,
    info: Vec<Pending>,
    xaxis: Option<(AxisKind, std::ops::Range<usize>)>,
    categories: Vec<String>,
    ycategories: Vec<String>,
    xnames: Vec<String>,
    znames: Vec<(String, String, String)>,
    cnames: Vec<String>,
    box_grouped: bool,
    fft_hz: bool,
    baselines: Baselines,
    has_box: bool,
    has_strip: bool,
    polar: bool,
}

impl PanelBuild {
    fn x_kind(&self) -> AxisKind {
        self.xaxis.as_ref().map_or(AxisKind::Number, |(k, _)| *k)
    }
}

#[derive(Default)]
struct Baselines {
    curves: Vec<(usize, Vec<f64>)>,
    spans: Vec<(f64, f64)>,
    reports: Vec<String>,
}

fn build_panel(
    spec: &PanelSpec,
    settings: &FigureSettings,
    lookup: &Lookup,
    cache: &mut DataCache,
    summary: Option<Arc<Table>>,
) -> Result<Panel, Error> {
    let style = &settings.style;
    check_layer_mix(spec)?;
    let mut b = load_layers(spec, style, lookup, cache, summary)?;
    b.tell_labels_apart();
    if spec.stats {
        legend_stats(&mut b.series)?;
    }
    let density = count(spec, &mut b.series)?;
    let normed_kde = b.normalise(spec)?;
    if b.has_box {
        b.box_stats(spec);
    }
    if b.has_strip && !b.box_grouped && !b.has_box {
        b.strips_by_column();
    }
    let cat_notes = if spec.stats && (b.has_box || b.has_strip) {
        b.group_notes()
    } else {
        Vec::new()
    };
    let strip_dodged = b.dodge_strips();
    if b.has_strip && b.has_box {
        b.strip_colours(style);
    }
    let bold_categories = match &spec.highlight {
        Some(h) => b.highlight(h, style)?,
        None => Vec::new(),
    };
    let (mut levels, mean_reports) = b.group_levels(spec, style, strip_dodged)?;
    if spec.stacked {
        stack(&mut b.series)?;
    }
    levels.extend(baseline_marks(&b.series, &b.baselines.curves));
    let fits = b.add_fits(spec)?;
    let mut fit_reports = fits.reports;
    fit_reports.extend(mean_reports);
    fit_reports.extend(std::mem::take(&mut b.baselines.reports));
    let notes = panel_notes(spec, &mut b.series, fits.stat_notes, &mut fit_reports);
    let xlabel = spec
        .xlabel
        .clone()
        .or_else(|| b.xnames.first().cloned())
        .unwrap_or_else(|| "x".to_owned());
    let x_kind = b.x_kind();
    let mut marks = read_curves(
        spec,
        &mut b.series,
        x_kind,
        xlabel,
        style.foreground,
        &mut fit_reports,
    )?;
    marks.extend(levels);
    let parts = PanelParts {
        density,
        normed_kde,
        cat_notes,
        strip_dodged,
        bold_categories,
        marks,
        notes,
        fit_reports,
        residuals: fits.residuals,
        zero_lines: fits.zero_lines,
    };
    finish(spec, settings, b, parts)
}

fn poly_text(coef: &[f64]) -> String {
    let mut s = String::from("y = ");
    for (k, c) in coef.iter().enumerate() {
        let v = data::short(c.abs());
        let x = match k {
            0 => String::new(),
            1 => "·x".to_owned(),
            k => format!("·x^{k}"),
        };
        match (k, *c < 0.0) {
            (0, false) => s.push_str(&v),
            (0, true) => s.push_str(&format!("−{v}")),
            (_, false) => s.push_str(&format!(" + {v}{x}")),
            (_, true) => s.push_str(&format!(" − {v}{x}")),
        }
    }
    s
}

fn mix(a: Color, b: Color, t: f64) -> Color {
    let m = |x: u8, y: u8| (f64::from(x) * (1.0 - t) + f64::from(y) * t).round() as u8;
    Color(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

const MAX_CROSSINGS: usize = 12;

type GridAxis = (Vec<f64>, Vec<String>, Vec<usize>, String);

type YColumns = Vec<(Col, std::ops::Range<usize>)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correlations() {
        let x = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
        let y = [82.5, 68.723, 68.723, 66.83, 67.325, 54.924, 30.253];
        let (rs, n) = correlation(&x, &y, Corr::Spearman).unwrap();
        assert!((rs + 0.954_994).abs() < 1e-5, "{rs}");
        assert_eq!(n, 7);
        let (r, _) =
            correlation(&x, &[2.0, 4.0, 6.0, 8.0, 10.0, 12.0, 14.0], Corr::Pearson).unwrap();
        assert!((r - 1.0).abs() < 1e-12);
        assert!(correlation(&x[..2], &y[..2], Corr::Pearson).is_none());
        assert!(correlation(&x, &[1.0; 7], Corr::Pearson).is_none());
    }

    #[test]
    fn wildcards_match_names() {
        assert!(wildcard("run_*.csv", "run_a.csv"));
        assert!(wildcard("run_?.csv", "run_b.csv"));
        assert!(wildcard("*", "anything.csv"));
        assert!(!wildcard("run_?.csv", "run_ab.csv"));
        assert!(!wildcard("run_*.csv", "run_a.tsv"));
    }
}
