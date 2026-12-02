# EasyPlots

**EasyPlots is a plotting launcher for Macs, made for measurement files.** Press a shortcut, choose a file and its columns, and a figure fit for a report is saved as PNG, PDF or SVG.

<p align="center">
  <img src="docs/media/demo.gif" width="720" alt="The launcher: typing a command with suggestions for files and columns, a live preview beside the list, then two runs drawn as lines with their crossings ringed">
</p>

## About

Looking at two columns of a measurement file should be quick. In practice it means opening a notebook or a spreadsheet, and several minutes of work before anything appears. Making that plot good enough for a report or a paper takes longer still, and the next one seldom looks the same.

EasyPlots is built for that. Every plot starts with the same look, at a real size, with proper fonts and tick marks.

## From file to figure in seconds

Press ⌃⌥P. Pick the file, the type of plot and the columns from a list, or type them as one line:

```text
line run.csv x=time y=temp
```

A preview appears as you type. Press Return to see the full figure and Return again to save it. On an Apple M4, a plot of 50,000 points is drawn and saved in about 0.05 s.

A saved figure keeps the line that made it, so you can bring it back, change it, or run it on the next file.

## Installation

EasyPlots needs a Mac with Apple silicon and macOS 12 or later.

```sh
brew trust --cask praddy-31/tap/easyplots
brew install --cask praddy-31/tap/easyplots
```

To install without Homebrew, see [the DMG](docs/GUIDE.md#install). For a first try, open *Settings → Try it*: short lessons on sample data.

## Highlights

<table>
  <tr>
    <td align="center" width="33%"><img src="docs/gallery/scatter_err_fit.png" width="260" alt="Points with error bars and a fitted line, its equation in the legend"></td>
    <td align="center" width="33%"><img src="docs/gallery/strip_over_box.png" width="260" alt="Box plots per group with every measurement drawn on top"></td>
    <td align="center" width="33%"><img src="docs/gallery/panels_grid.png" width="260" alt="Four lettered panels: a line, a histogram, box plots and a log–log fit"></td>
  </tr>
</table>

- **16 plot types**, with overlays and several panels in one figure ([gallery](docs/GUIDE.md#gallery)).
- **Fits and readings**: fitted curves with their equation and R², error bars, peaks, slopes and areas.
- **No preparing of files**: CSV and text in most layouts, Excel and LibreOffice sheets, JSON, or a table on the clipboard.
- **Journal sizes** and colours chosen for colour-blind readers.
- **The same commands in the terminal**, for scripts and whole folders.

Figures are saved to `~/Plots`, and one is never overwritten. EasyPlots sends nothing anywhere.

## Limits

EasyPlots runs only on Apple silicon Macs. It makes still figures, not interactive charts or dashboards. For unusual figures or long analyses, writing code remains the better tool.

## Documentation

| | |
|---|---|
| [Guide](docs/GUIDE.md) | A tour, how a command is built, building from source |
| [Features](docs/FEATURES.md) | Every feature with an example |
| [Command language](docs/SPEC.md) | The full reference |
| [Architecture](docs/ARCHITECTURE.md) | How EasyPlots is built |

Bug reports and ideas are welcome as [issues](https://github.com/praddy-31/EasyPlots/issues).

## Acknowledgements

EasyPlots is built on [Tauri](https://tauri.app), [resvg](https://github.com/linebender/resvg) and many other projects, and its launcher is modelled on [fuzzel](https://codeberg.org/dnkl/fuzzel). The [credits](docs/GUIDE.md#credits) name them all.

## Licence

[MIT](LICENSE)
