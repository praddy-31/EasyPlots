//! Every command option, written once: its level, how it is written (`name=value`, a bare
//! word, or both), the help line the launcher shows, the plot types it does something for,
//! what it needs, the values it suggests and its other spellings. The parser (`command`)
//! and completion (`complete`) read their lists from this table.

use crate::spec::PlotKind::{self, *};

/// Where an option belongs: the whole figure (`--size=`), one panel (`title=`) or the
/// layer it follows (`y=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Figure,
    Panel,
    Layer,
}

/// One way of writing an option (`name=value` or the bare `name`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// Not written this way.
    No,
    /// Accepted, but not offered as a suggestion.
    Unlisted,
    /// Accepted and offered, with this help line.
    Listed(&'static str),
}

/// Another option the panel must have for this one to work, e.g. `fitrange=` needs `fit=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Need {
    /// Shown as "needs …" beside the suggestion.
    pub shown: &'static str,
    /// Words that count as having it, matched at their start.
    pub any_of: &'static [&'static str],
}

/// The values suggested after `name=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Values {
    None,
    List(&'static [&'static str]),
    Colors,
}

impl Values {
    pub fn list(self) -> Vec<&'static str> {
        match self {
            Values::None => Vec::new(),
            Values::List(v) => v.to_vec(),
            Values::Colors => crate::spec::NAMED_COLORS.iter().map(|(n, _)| *n).collect(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct OptionSpec {
    pub name: &'static str,
    pub level: Level,
    pub key: Form,
    pub flag: Form,
    /// Does it do anything for this plot type? Completion only offers those.
    pub fits: fn(PlotKind) -> bool,
    pub needs: Option<Need>,
    pub values: Values,
    /// Written several times, each adding a mark (`hline=`).
    pub repeatable: bool,
    /// Other spellings that mean the same option (`colour=`).
    pub aliases: &'static [&'static str],
    /// Retired spellings still counted as this option but refused by the parser.
    pub old_names: &'static [&'static str],
}

impl OptionSpec {
    /// The name and its aliases.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        std::iter::once(self.name).chain(self.aliases.iter().copied())
    }

    fn spellings(&self) -> impl Iterator<Item = &'static str> {
        self.names().chain(self.old_names.iter().copied())
    }

    fn spelled(&self, word: &str) -> bool {
        self.spellings().any(|s| s.eq_ignore_ascii_case(word))
    }

    const fn new(name: &'static str, level: Level) -> Self {
        OptionSpec {
            name,
            level,
            key: Form::No,
            flag: Form::No,
            fits: |_| true,
            needs: None,
            values: Values::None,
            repeatable: false,
            aliases: &[],
            old_names: &[],
        }
    }
    const fn key(mut self, help: &'static str) -> Self {
        self.key = Form::Listed(help);
        self
    }
    const fn flag(mut self, help: &'static str) -> Self {
        self.flag = Form::Listed(help);
        self
    }
    const fn unlisted_key(mut self) -> Self {
        self.key = Form::Unlisted;
        self
    }
    const fn unlisted_flag(mut self) -> Self {
        self.flag = Form::Unlisted;
        self
    }
    const fn fits(mut self, fits: fn(PlotKind) -> bool) -> Self {
        self.fits = fits;
        self
    }
    const fn needs(mut self, need: Need) -> Self {
        self.needs = Some(need);
        self
    }
    const fn values(mut self, values: &'static [&'static str]) -> Self {
        self.values = Values::List(values);
        self
    }
    const fn colours(mut self) -> Self {
        self.values = Values::Colors;
        self
    }
    const fn repeats(mut self) -> Self {
        self.repeatable = true;
        self
    }
    const fn alias(mut self, aliases: &'static [&'static str]) -> Self {
        self.aliases = aliases;
        self
    }
    const fn old_name(mut self, old: &'static [&'static str]) -> Self {
        self.old_names = old;
        self
    }
}

const fn layer(name: &'static str) -> OptionSpec {
    OptionSpec::new(name, Level::Layer)
}
const fn panel(name: &'static str) -> OptionSpec {
    OptionSpec::new(name, Level::Panel)
}
const fn figure(name: &'static str) -> OptionSpec {
    OptionSpec::new(name, Level::Figure)
}

fn lines(k: PlotKind) -> bool {
    matches!(k, Line | Step | Kde | Polar | Area | Fft)
}
fn xy(k: PlotKind) -> bool {
    matches!(k, Line | Scatter | Bar | Step | Area)
}
fn grid(k: PlotKind) -> bool {
    matches!(k, Heatmap | Contour)
}
fn fitted(k: PlotKind) -> bool {
    matches!(k, Line | Scatter | Step | Resid | Qq)
}
fn curves(k: PlotKind) -> bool {
    matches!(k, Line | Scatter | Step | Area | Kde | Fft)
}
fn changed_y(k: PlotKind) -> bool {
    matches!(k, Line | Scatter | Step | Area)
}
fn plain_axes(k: PlotKind) -> bool {
    !grid(k) && k != Polar
}

const FIT: Need = Need {
    shown: "fit=",
    any_of: &["fit="],
};
const RIGHT_AXIS: Need = Need {
    shown: "axis=right",
    any_of: &["axis=", "y2="],
};

const MARKERS: &[&str] = &[
    "o",
    "s",
    "^",
    "v",
    "d",
    "open-circle",
    "open-square",
    "open-triangle",
    "open-triangle-down",
    "open-diamond",
    "x",
    "+",
    "none",
];
const SIZES: &[&str] = &[
    "6x4in",
    "15x10cm",
    "column",
    "double",
    "acs",
    "acs-double",
    "aip",
    "aip-double",
    "aps",
    "aps-double",
    "rsc",
    "rsc-double",
    "nature",
    "nature-double",
    "science",
    "science-mid",
    "science-double",
    "elsevier",
    "elsevier-mid",
    "elsevier-double",
];
const SIZE_RATIOS: &[&str] = &["2,1", "3,1", "1,2", "2,1,1"];

/// Every option, in the order completion offers them.
pub const OPTIONS: &[OptionSpec] = &[
    layer("x").key("x column (hist, kde: the values to count)"),
    layer("y").key("y column(s), comma-separated"),
    layer("label").key("legend text").fits(|k| k != Heatmap),
    layer("color")
        .key("colour, or one per y column: orange,blue")
        .fits(|k| !grid(k))
        .colours()
        .alias(&["colour"]),
    layer("dash")
        .key("solid, dashed, dotted, dashdot")
        .fits(lines)
        .values(&["solid", "dashed", "dotted", "dashdot"])
        .alias(&["style"]),
    layer("marker")
        .key("point shape: o s ^ v d, open-circle…, x +; one per column")
        .fits(|k| matches!(k, Line | Scatter | Step | Polar | Strip))
        .values(MARKERS),
    layer("markers")
        .flag("draw markers on the line")
        .fits(|k| matches!(k, Line | Scatter | Step | Polar)),
    layer("where").key("keep rows, e.g. \"temp > 20\""),
    layer("err")
        .key("error bar column(s); with stat=: sd, sem, ci95 or iqr")
        .fits(|k| matches!(k, Line | Scatter | Bar | Step))
        .alias(&["yerr"]),
    layer("xerr")
        .key("horizontal error bar column")
        .fits(|k| matches!(k, Line | Scatter)),
    layer("band")
        .flag("error as a shaded band around the line")
        .fits(|k| matches!(k, Line | Step)),
    layer("fit")
        .key("fitted curve: linear, poly2, exp… or a formula: \"a*exp(-x/b)+c\"")
        .fits(fitted)
        .values(&crate::spec::Fit::NAMES),
    layer("fitband")
        .flag("shade the fit's 95% confidence band")
        .fits(fitted)
        .needs(FIT),
    layer("through0")
        .flag("fit a polynomial through 0, 0")
        .fits(fitted)
        .needs(FIT),
    layer("weighted")
        .flag("fit: points count by 1/error² (err=)")
        .fits(fitted)
        .needs(FIT),
    layer("fitrange")
        .key("fit only this x range, e.g. 2:8")
        .fits(fitted)
        .needs(FIT),
    layer("start")
        .key("rough guesses for a formula fit, e.g. a:1,b:10")
        .fits(fitted)
        .needs(FIT),
    panel("residuals")
        .flag("a strip under the plot: each point's distance from the fit")
        .fits(|k| matches!(k, Line | Scatter | Step))
        .needs(FIT),
    panel("fitstats")
        .flag("the fit's numbers in a corner: parameters ± error, R², RMSE, N")
        .unlisted_key()
        .fits(fitted)
        .needs(FIT),
    layer("smooth")
        .key("moving average over this many rows, e.g. 5")
        .fits(|k| xy(k) || matches!(k, Polar | Fft)),
    layer("baseline")
        .key("take off a baseline fitted over x ranges: 0:5,90:100 (poly2,0:5,… for a curve)")
        .fits(changed_y),
    layer("showbaseline")
        .flag("draw the fitted baseline instead of taking it off, to check it")
        .fits(changed_y)
        .needs(Need {
            shown: "baseline=",
            any_of: &["baseline="],
        }),
    layer("norm")
        .key("scale each curve: max (top at 1), first, area (area 1), range (0 to 1)")
        .fits(curves)
        .values(&["max", "first", "area", "range"]),
    panel("cross")
        .key(
            "curves: where the curves cross each other · or numbers: where each crosses that y \
             (cross=50) · one or the other",
        )
        .unlisted_flag()
        .fits(|k| curves(k) || k == Resid)
        .values(&["curves"]),
    panel("crosslabel")
        .key("what is written at each crossing: x, y, xy or off")
        .fits(|k| curves(k) || k == Resid)
        .needs(Need {
            shown: "cross=",
            any_of: &["cross="],
        })
        .values(&["x", "y", "xy", "off"]),
    panel("hist")
        .flag("resid: count the residuals into a histogram (with bins=)")
        .fits(|k| k == Resid),
    panel("ybreak")
        .key("leave an empty range out of the y axis (a broken axis), e.g. 20:80")
        .fits(plain_axes),
    layer("slope")
        .flag("plot the slope dy/dx instead of y")
        .fits(changed_y),
    layer("integral")
        .flag("plot the running area under y instead of y")
        .fits(changed_y),
    panel("peaks")
        .flag(
            "mark each curve's highest peak (peaks=3: the 3 most prominent; peaks=storage: only \
             curve storage)",
        )
        .unlisted_key()
        .fits(curves),
    panel("dips")
        .flag(
            "mark each curve's lowest dip (dips=3: the 3 deepest; dips=storage: only curve \
             storage)",
        )
        .unlisted_key()
        .fits(curves),
    panel("onset")
        .flag(
            "mark where a step starts (two tangents); onset=20:40 sets the flat range, \
             onset=storage one curve",
        )
        .unlisted_key()
        .fits(curves),
    panel("area")
        .key("shade and measure the area under the curve, e.g. 2:8")
        .fits(curves),
    layer("skiplines").key("lines above the header row to ignore (a file's preamble), e.g. 3"),
    layer("skiprows").key("first data rows below the header to leave out (a warm-up), e.g. 10"),
    layer("every").key("keep every n-th row, e.g. 5"),
    layer("clip").key("values outside this range count as missing, e.g. 0:100"),
    layer("dropna").flag("leave out rows with a blank in a drawn column"),
    panel("summary")
        .flag(
            "writes N and mean ± sd: in the legend, or under each group (box, violin, strip, bar \
             with stat=)",
        )
        .fits(plain_axes),
    layer("by")
        .key("one series per value of a column, each its own colour, e.g. by=bed")
        .fits(plain_axes),
    layer("groups")
        .key("keep only these groups, in this order, e.g. groups=Cold,Hot")
        .fits(plain_axes),
    panel("horizontal")
        .flag("lay bars, boxes, violins or strips along x, the groups down the side")
        .fits(PlotKind::is_grouped),
    panel("highlight")
        .key("colour these bars or groups, the rest grey, e.g. highlight=\"Bed temperature\"")
        .fits(plain_axes),
    panel("mean")
        .flag("a line at each strip group's mean (mean=label: with its value)")
        .unlisted_key()
        .fits(|k| k == Strip)
        .values(&["label", "line", "off"]),
    panel("median")
        .flag("a dashed line at each strip group's median (median=label: with its value)")
        .unlisted_key()
        .fits(|k| k == Strip)
        .values(&["label", "line", "off"]),
    panel("jitter")
        .flag("strip: spread the dots at random instead of side by side")
        .fits(|k| k == Strip),
    layer("stat")
        .key("one value per file or group: mean or median (bars with error bars)")
        .fits(|k| matches!(k, Bar | Scatter | Line))
        .values(&["mean", "median"]),
    layer("sheet").key("workbook sheet: a name or number"),
    layer("axis")
        .key("right: a second y axis")
        .fits(xy)
        .values(&["right", "left"]),
    layer("step")
        .key("where steps change: pre, mid, post")
        .fits(|k| k == Step)
        .values(&["post", "pre", "mid"]),
    layer("between")
        .flag("area between two y columns")
        .fits(|k| k == Area),
    panel("stacked")
        .flag("stack bars, areas or histograms")
        .fits(|k| matches!(k, Bar | Area | Hist)),
    panel("grouped").unlisted_flag(),
    panel("bins")
        .key("histogram bins, e.g. 30")
        .fits(|k| matches!(k, Hist | Resid))
        .values(&["auto", "10", "20", "30", "50"]),
    panel("density")
        .flag("histogram as density")
        .fits(|k| matches!(k, Hist | Resid)),
    layer("z").key("value column (heatmap, contour)").fits(grid),
    layer("c")
        .key("scatter: colour each point by a number column, with a colour bar")
        .fits(|k| k == Scatter),
    panel("cmap")
        .key("colour map: viridis, magma, coolwarm…")
        .fits(|k| grid(k) || k == Scatter)
        .values(&crate::colormap::NAMES),
    panel("zlim")
        .key("colour range, e.g. 0:1")
        .fits(|k| grid(k) || k == Scatter),
    panel("zlabel")
        .key("colour bar label")
        .fits(|k| grid(k) || k == Scatter),
    panel("levels")
        .key("number of contour levels")
        .fits(|k| k == Contour)
        .values(&["5", "10", "20"]),
    panel("filled")
        .flag("filled contours")
        .fits(|k| k == Contour),
    panel("values")
        .flag("write each value on its bar, point or heatmap cell")
        .key("values with these decimals, e.g. %.1f or %.0f%; %.1f+- adds the error")
        .fits(|k| matches!(k, Heatmap | Bar | Line | Scatter | Step))
        .values(&["%.0f", "%.1f", "%.2f", "%.0f%", "%.1f+-"]),
    panel("fitlabel")
        .key("where the fit's equation goes: legend, tr, tl, br, bl, @x,y, off")
        .needs(FIT)
        .values(&["legend", "tr", "tl", "br", "bl", "off"]),
    panel("fitdigits")
        .key("significant figures in the fit's equation, e.g. 4")
        .needs(FIT),
    panel("fitnames")
        .key("the equation's names: columns (yield = … dose) or labels (from xlabel= and ylabel=)")
        .fits(fitted)
        .needs(FIT)
        .values(&["columns", "labels"]),
    panel("corr")
        .flag("correlation r of x and y in a corner (corr=spearman: r_s)")
        .unlisted_key()
        .values(&["pearson", "spearman"]),
    panel("bw")
        .key("smoothing width for kde and violin")
        .fits(|k| matches!(k, Kde | Violin)),
    panel("angle")
        .key("polar angles: deg or rad")
        .fits(|k| k == Polar)
        .values(&["deg", "rad"]),
    layer("width")
        .key("line width in points")
        .fits(lines)
        .alias(&["lw"]),
    layer("alpha").key("opacity, 0–1").fits(|k| k != Heatmap),
    panel("title").key("plot title"),
    panel("xlabel").key("x axis label"),
    panel("ylabel").key("y axis label"),
    panel("xlim").key("x range and tick step, e.g. 0:10 or 0:100:20"),
    panel("ylim").key("y range and tick step, e.g. :5 or 0:1:0.25"),
    panel("hline")
        .key("dashed line across at these y values, e.g. 0 or 20:\"limit\"")
        .fits(|k| k != Polar)
        .repeats(),
    panel("vline")
        .key("dashed line down at these x values (a label after :)")
        .fits(|k| k != Polar)
        .repeats(),
    panel("span")
        .key("shaded x region, e.g. 2:5 or 2:5:\"heating\"")
        .fits(|k| k != Polar)
        .repeats(),
    panel("yspan")
        .key("shaded y region, e.g. 20:25")
        .fits(|k| k != Polar)
        .repeats(),
    panel("hline2")
        .key("dashed line at a right-axis value (axis=right or y2=)")
        .fits(|k| k != Polar)
        .repeats(),
    panel("yspan2")
        .key("shaded region in right-axis units")
        .fits(|k| k != Polar)
        .repeats(),
    panel("vline2")
        .key("dashed line at a top-axis (x2=) value")
        .fits(|k| k != Polar)
        .repeats(),
    panel("note")
        .key("text at a point or corner, e.g. note=\"start\"@0.5,20 or note=\"n = 6\"@tr")
        .fits(|k| k != Polar)
        .repeats(),
    panel("arrow")
        .key("text with an arrow to a point, e.g. arrow=\"peak\"@12,30")
        .fits(|k| k != Polar)
        .repeats(),
    panel("x2")
        .key("top x axis from a formula of x, e.g. \"1240/x\"")
        .fits(|k| !matches!(k, Polar | Bar | Box | Violin | Strip)),
    panel("x2label")
        .key("top x axis label")
        .fits(|k| !matches!(k, Polar | Bar | Box | Violin | Strip)),
    panel("y2")
        .key("right y axis from a formula of y, e.g. \"y*1.8+32\"")
        .fits(|k| !matches!(k, Polar | Heatmap | Contour)),
    panel("rect")
        .key("a rectangle: x range, y range, e.g. 2:5:20:25 (or 2:5:20:25:\"A\")")
        .fits(|k| k != Polar)
        .repeats(),
    panel("circle")
        .key("a ring around a point, e.g. @3.5,25.6 or \"peak\"@3.5,25.6")
        .fits(|k| k != Polar)
        .repeats(),
    panel("segment")
        .key("a straight line between two points, e.g. 0,20:10,30")
        .fits(|k| k != Polar)
        .repeats(),
    panel("inset")
        .key("zoomed copy of an x range inside the plot, e.g. 5:8 (or 5:8:20:25)")
        .fits(|k| !matches!(k, Polar | Box | Violin | Strip)),
    panel("inset_at")
        .key("the inset's corner: tr, tl, br or bl (default: the emptiest)")
        .fits(|k| !matches!(k, Polar | Box | Violin | Strip))
        .needs(Need {
            shown: "inset=",
            any_of: &["inset="],
        })
        .values(&["tr", "tl", "br", "bl"]),
    panel("scale")
        .key("fft: amplitude (default), power or db")
        .fits(|k| k == Fft)
        .values(&["amplitude", "power", "db"]),
    panel("window")
        .key("fft: hann (default) or none")
        .fits(|k| k == Fft)
        .values(&["hann", "none"]),
    panel("logx").flag("logarithmic x axis").fits(plain_axes),
    panel("logy").flag("logarithmic y axis").fits(plain_axes),
    panel("logy2")
        .flag("logarithmic right y axis")
        .needs(RIGHT_AXIS),
    panel("legend")
        .key("this panel's legend: best, tr, tl, br, bl, out, off")
        .values(&["best", "tr", "tl", "br", "bl", "out", "off"]),
    panel("grid")
        .key("on, off, x or y (lines along one axis only)")
        .values(&["on", "off", "y", "x"]),
    panel("y2label")
        .key("right y axis label")
        .fits(xy)
        .needs(RIGHT_AXIS),
    panel("y2lim")
        .key("right y range and tick step")
        .fits(xy)
        .needs(RIGHT_AXIS),
    panel("axiscolor")
        .key("off: keep both y axes black")
        .values(&["off", "on"])
        .alias(&["axiscolour"]),
    figure("out").key("file name for this plot"),
    figure("format")
        .key("png, pdf or svg")
        .values(&["png", "pdf", "svg"]),
    figure("size")
        .key("figure size, e.g. 6x4in, or a journal's: acs, aip, aps-double…")
        .values(SIZES),
    figure("dpi")
        .key("PNG resolution")
        .values(&["150", "300", "600"]),
    figure("theme")
        .key("paper, light, dark or palette")
        .values(&crate::style::THEMES),
    figure("font")
        .key("STIX Two, Latin Modern or Source Sans")
        .values(&["auto", "STIX Two", "Latin Modern", "Source Sans"]),
    figure("style").key("a style file from the styles folder"),
    figure("layout")
        .key("panel rows x columns, e.g. 2x1")
        .values(&["1x2", "2x1", "2x2", "1x3", "3x1"])
        .old_name(&["grid"]),
    figure("sharex").flag("panels share the x axis"),
    figure("sharey").flag("panels share the y axis"),
    figure("suptitle").key("title over all panels"),
    figure("letters").flag("(a), (b)… on the panels"),
    figure("widths")
        .key("relative widths of the panel columns, e.g. 2,1")
        .values(SIZE_RATIOS),
    figure("heights")
        .key("relative heights of the panel rows, e.g. 3,1")
        .values(SIZE_RATIOS),
    figure("legend")
        .key(
            "one legend for the whole figure: top (the default for several panels), bottom, \
             right; off: one per panel",
        )
        .values(&["top", "bottom", "right", "off"]),
];

fn at(level: Level) -> impl Iterator<Item = &'static OptionSpec> {
    OPTIONS.iter().filter(move |o| o.level == level)
}

/// The option written as `word=…` (any spelling, any case): a figure option when `figure`
/// (written `--word=`), else a layer or panel option.
pub fn key(word: &str, figure: bool) -> Option<&'static OptionSpec> {
    OPTIONS
        .iter()
        .find(|o| (o.level == Level::Figure) == figure && o.key != Form::No && o.spelled(word))
}

/// The option written as the bare `word` (any case), like [`key`].
pub fn flag(word: &str, figure: bool) -> Option<&'static OptionSpec> {
    OPTIONS
        .iter()
        .find(|o| (o.level == Level::Figure) == figure && o.flag != Form::No && o.spelled(word))
}

/// Every spelling written `name=…` at this level, in table order.
pub fn keys(level: Level) -> impl Iterator<Item = &'static str> {
    at(level)
        .filter(|o| o.key != Form::No)
        .flat_map(OptionSpec::spellings)
}

/// Every bare word at this level, in table order.
pub fn flags(level: Level) -> impl Iterator<Item = &'static str> {
    at(level)
        .filter(|o| o.flag != Form::No)
        .flat_map(OptionSpec::spellings)
}

/// The values to suggest after `key=` (`--key=` for a figure option), under any of the
/// option's names.
pub fn values(key: &str) -> Vec<&'static str> {
    let (word, figure) = match key.strip_prefix("--") {
        Some(k) => (k, true),
        None => (key, false),
    };
    OPTIONS
        .iter()
        .find(|o| {
            (o.level == Level::Figure) == figure
                && o.key != Form::No
                && o.names().any(|n| n.eq_ignore_ascii_case(word))
        })
        .map_or_else(Vec::new, |o| o.values.list())
}

/// Each suggestion the table offers, in order: its label (`fit=`, `markers`, `--size=`),
/// help line and option. An option written both ways is offered bare first.
pub fn listed() -> impl Iterator<Item = (String, &'static str, &'static OptionSpec)> {
    OPTIONS.iter().flat_map(|o| {
        let dashes = if o.level == Level::Figure { "--" } else { "" };
        let flag = match o.flag {
            Form::Listed(help) => Some((format!("{dashes}{}", o.name), help, o)),
            _ => None,
        };
        let key = match o.key {
            Form::Listed(help) => Some((format!("{dashes}{}=", o.name), help, o)),
            _ => None,
        };
        flag.into_iter().chain(key)
    })
}

impl Need {
    /// Does one of the panel's words supply it?
    pub fn met_by(&self, panel: &[&str]) -> bool {
        panel.iter().any(|w| {
            let w = w.to_ascii_lowercase();
            self.any_of.iter().any(|k| w.starts_with(k))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEATURES: &str = include_str!("../../../docs/FEATURES.md");
    const COMMAND_MAP: &str = include_str!("../../../docs/COMMAND_MAP.md");

    fn word_char(c: char) -> bool {
        c.is_ascii_alphanumeric() || c == '_' || c == '-'
    }

    fn mentions(text: &str, option: &str) -> bool {
        text.match_indices(option).any(|(i, _)| {
            let before = text[..i].chars().next_back().is_none_or(|c| !word_char(c));
            let after = option.ends_with('=')
                || text[i + option.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| !word_char(c) && c != '=');
            before && after
        })
    }

    fn unmentioned(doc: &str) -> Vec<&'static str> {
        let code = doc
            .split('`')
            .skip(1)
            .step_by(2)
            .collect::<Vec<_>>()
            .join(" ");
        OPTIONS
            .iter()
            .filter(|o| {
                let dashes = if o.level == Level::Figure { "--" } else { "" };
                let key = o.key != Form::No && mentions(&code, &format!("{dashes}{}=", o.name));
                let flag = o.flag != Form::No && mentions(&code, &format!("{dashes}{}", o.name));
                !key && !flag
            })
            .map(|o| o.name)
            .collect()
    }

    fn map_options(doc: &str) -> Vec<String> {
        let map = doc.split("## Map 1").nth(1).unwrap_or_default();
        let map = map.split("```mermaid").nth(1).unwrap_or_default();
        let map = map.split("```").next().unwrap_or_default();
        map.split(|c: char| !(word_char(c) || c == '='))
            .filter(|t| t.starts_with("--") || t.contains('='))
            .map(|t| {
                t.split_once('=')
                    .map_or(t.to_owned(), |(k, _)| format!("{k}="))
            })
            .filter(|t| !t.trim_start_matches('-').trim_end_matches('=').is_empty())
            .collect()
    }

    fn in_table(option: &str) -> bool {
        let figure = option.starts_with("--");
        let keyed = option.ends_with('=');
        let name = option.trim_start_matches('-').trim_end_matches('=');
        OPTIONS.iter().any(|o| {
            (o.level == Level::Figure) == figure
                && (if keyed { o.key } else { o.flag }) != Form::No
                && o.names().any(|n| n == name)
        })
    }

    fn not_in_table(doc: &str) -> Vec<String> {
        map_options(doc)
            .into_iter()
            .filter(|o| !in_table(o))
            .collect()
    }

    #[test]
    fn every_option_is_in_the_feature_list() {
        assert_eq!(unmentioned(FEATURES), Vec::<&str>::new());
    }

    #[test]
    fn the_command_map_names_only_real_options() {
        assert!(map_options(COMMAND_MAP).len() > 60);
        assert_eq!(not_in_table(COMMAND_MAP), Vec::<String>::new());
    }

    #[test]
    fn the_doc_checks_catch_a_gap() {
        let features = FEATURES.replace("`fitband`", "").replace(" fitband", "");
        assert_eq!(unmentioned(&features), ["fitband"]);
        let map = COMMAND_MAP.replace("--letters", "--letters --gutter=4 fitlines=2");
        assert_eq!(not_in_table(&map), ["--gutter=", "fitlines="]);
    }
}
