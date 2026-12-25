// A made-up template that only the tests use. It has what `policy` doesn't: an example document, a field
// that's a dictionary, a tip of its own, and a font from its `fonts/` folder. That font is Font Awesome,
// which the tests put there from Pyroxene's own `assets/fonts/`.

#let report-font = "Libertinus Serif"
#let report-ink = rgb("#4A3B52")

#let report-table(columns: auto, ..cells) = table(columns: columns, stroke: 0.5pt + report-ink, ..cells)
#let report-th(body) = strong(body)

#let report-box(name, body) = block(width: 100%, stroke: 0.5pt + report-ink, inset: 8pt)[#smallcaps(name): #body]
#let report-notice(body) = report-box("Notice", body)
#let report-tip(body) = report-box("Tip", body)
#let report-caution(body) = report-box("Caution", body)
#let report-warning(body) = report-box("Warning", body)
#let report-danger(body) = report-box("Danger", body)

#let report-cover(title, subtitle, author, date, version, meta) = {
  text(font: "Font Awesome 6 Free Solid", size: 40pt, "\u{f02d}")
  heading(outlined: false, title)
  for line in (subtitle, author, date, version) {
    if line != none [#line \ ]
  }
  for (name, value) in meta [#name: #value \ ]
  pagebreak()
}

#let report(
  title: "Untitled report",
  subtitle: none,
  author: none,
  date: none,
  version: none,
  meta: (:),  // more lines for the cover
  paper: "us-letter",
  cover: true,
  toc: true,
  logo: none,
  font: report-font,
  body,
) = {
  set document(title: title, author: if author == none { () } else { author })
  set page(paper: paper, numbering: "1", header: logo)
  set text(font: font)
  if cover { report-cover(title, subtitle, author, date, version, meta) }
  if toc { outline() }
  body
}
