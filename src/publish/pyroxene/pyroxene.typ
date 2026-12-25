// Pyroxene's own template, for notes and reports. A note starts with its title and goes straight on.
// A report (`layout: report`) gets a cover and a table of contents.
//
// It only uses the fonts built into Typst, so a document looks the same on every computer.
//
// An export writes this file into the document, so it can't read any other file, and what it defines
// mustn't clash with the names in `writer::FALLBACKS`, except to replace them.

#let pyx-ink = rgb("#1B1F27")
#let pyx-dim = rgb("#5C6470")
#let pyx-line = rgb("#CDD3D8")

// ---- What Pyroxene writes for callouts, tables and code ----

#let callout(kind, title: none, body) = {
  let colour = (
    note: rgb("#2B6A8A"), info: rgb("#2B6A8A"), tip: rgb("#3A6525"), success: rgb("#3A6525"),
    caution: rgb("#7A6A12"), warning: rgb("#8F5C18"), danger: rgb("#B53D3A"),
  ).at(kind, default: rgb("#2B6A8A"))
  // the kind stays in words, because colour alone is lost in a black and white print
  let name = upper(kind.first()) + kind.slice(1)
  block(width: 100%, above: 1.4em, below: 1.4em, inset: (x: 12pt, y: 10pt), radius: 3pt, fill: colour.lighten(91%), {
    block(below: 0.7em, sticky: true, text(weight: "bold", fill: colour, if title == none { name } else [#name: #title]))
    body
  })
}

#let data-table(columns: auto, ..cells) = block(above: 1.4em, below: 1.4em, {
  set text(size: 0.92em)
  table(
    columns: columns,
    align: left + top,
    inset: (x: 8pt, y: 6pt),
    stroke: (x, y) => (top: if y == 0 { 1pt + pyx-ink } else if y == 1 { 0.6pt + pyx-ink } else { 0.4pt + pyx-line }, bottom: 0.4pt + pyx-line),
    ..cells,
  )
})

#let code-block(size: 8.5pt, body) = block(
  width: 100%, above: 1.3em, below: 1.3em, inset: (x: 11pt, y: 9pt), radius: 3pt, fill: rgb("#F3F5F6"),
  { set text(size: size); body },
)

// ---- The two ways a document starts ----

// Author, date, version, then anything in `details`, leaving out what isn't given.
#let pyx-facts(author, date, version, details) = {
  let facts = ()
  if author != none { facts.push(("Author", if type(author) == array { author.join(", ") } else { author })) }
  if date != none { facts.push(("Date", date)) }
  if version != none { facts.push(("Version", version)) }
  if details == none { facts } else { facts + details.pairs() }
}

#let pyx-note-title(title, subtitle, facts, accent) = {
  block(below: 14pt, text(size: 21pt, weight: "bold", title))
  if subtitle != none { block(above: 14pt, below: 12pt, text(size: 12.5pt, fill: pyx-dim, subtitle)) }
  if facts.len() > 0 {
    block(above: 12pt, text(size: 9.5pt, fill: pyx-dim, facts.map(((name, value)) => {
      if name in ("Author", "Date") { value } else [#name #value]
    }).join([#h(0.6em)·#h(0.6em)])))
  }
  block(above: 1.1em, below: 1.8em, line(length: 100%, stroke: 1.2pt + accent))
}

// The corner of a cut stone, in shades of the accent.
#let pyx-facets(accent) = {
  box(width: 7.2cm, height: 8.4cm, {
    let p(fill, ..pts) = place(top + left, polygon(fill: fill, ..pts))
    p(accent.lighten(20%), (1.6cm, 0cm), (7.2cm, 0cm), (4.6cm, 2.6cm))
    p(accent.lighten(55%), (0cm, 0cm), (1.6cm, 0cm), (4.6cm, 2.6cm))
    p(accent, (7.2cm, 0cm), (7.2cm, 5.2cm), (4.6cm, 2.6cm))
    p(accent.darken(35%), (7.2cm, 5.2cm), (7.2cm, 8.4cm), (4.6cm, 2.6cm))
  })
}

#let pyx-cover(title, subtitle, facts, accent) = page(margin: (x: 2.6cm, y: 2.6cm), header: none, footer: none, {
  place(top + right, dx: 2.6cm, dy: -2.6cm, pyx-facets(accent))
  v(1fr)
  block(width: 86%, {
    set par(leading: 0.45em)
    text(size: 32pt, weight: "bold", hyphenate: false, title)
  })
  if subtitle != none { block(above: 22pt, width: 80%, text(size: 15pt, fill: pyx-dim, subtitle)) }
  block(above: 2em, below: 2em, line(length: 3.2cm, stroke: 2.4pt + accent))
  if facts.len() > 0 {
    grid(
      columns: (auto, 1fr), column-gutter: 1.4em, row-gutter: 0.75em,
      ..facts.map(((name, value)) => (text(fill: pyx-dim, name), [#value])).flatten(),
    )
  }
  v(1.6fr)
})

// ---- The template ----

#let pyroxene(
  title: "Untitled",
  subtitle: none,
  author: none,
  date: none,
  version: none,
  layout: "note",      // or "report"
  toc: auto,           // auto: only in a report
  details: (:),        // more lines for the title, such as ("Status": "Draft")
  paper: "us-letter",  // or "a4"
  accent: "#12734A",
  body,
) = {
  assert(type(accent) == str, message: "accent has to be a colour in quotes, such as \"#5B4A9E\"")
  let accent = rgb(accent)
  // any other layout is a note: other programs use this key too, such as `layout: post`
  let report = layout == "report"
  let facts = pyx-facts(author, date, version, details)

  set document(title: title, author: if author == none { () } else { author })
  set text(font: "Libertinus Serif", size: 11pt, fill: pyx-ink, lang: "en")
  set par(leading: 0.68em, spacing: 1.15em)
  set page(
    paper: lower(paper),
    margin: (x: 2.6cm, top: 2.5cm, bottom: 2.4cm),
    footer: context {
      set text(size: 9pt, fill: pyx-dim)
      grid(columns: (1fr, auto), title, [#counter(page).display() / #counter(page).final().first()])
    },
  )

  show heading: set text(weight: "bold")
  show heading: set block(above: 1.7em, below: 0.8em, sticky: true)
  show heading.where(level: 1): set text(size: 16pt, fill: accent)
  show heading.where(level: 2): set text(size: 13pt)
  show heading.where(level: 3): set text(size: 11.5pt)
  show heading.where(level: 4): set text(size: 11pt, fill: pyx-dim)

  show link: set text(fill: accent)
  show raw: set text(font: "DejaVu Sans Mono")
  show raw.where(block: false): it => box(fill: rgb("#F3F5F6"), inset: (x: 3pt), outset: (y: 3pt), radius: 2pt, it)
  show quote.where(block: true): it => block(above: 1.3em, below: 1.3em, stroke: (left: 2pt + pyx-line), inset: (left: 12pt, y: 3pt), {
    set par(spacing: 0.8em)
    text(fill: pyx-dim, it.body)
  })
  set list(indent: 0.6em, body-indent: 0.6em)
  set enum(indent: 0.6em, body-indent: 0.6em)
  show figure.caption: set text(size: 9.5pt, fill: pyx-dim)

  if report {
    pyx-cover(title, subtitle, facts, accent)
    counter(page).update(1)
  } else {
    pyx-note-title(title, subtitle, facts, accent)
  }
  if toc == true or (toc == auto and report) {
    show outline.entry.where(level: 1): set block(above: 1.1em)
    show outline.entry.where(level: 1): set text(weight: "bold")
    outline(depth: 3, indent: 1.2em)
    if report { pagebreak() } else { v(1.2em) }
  }
  body
}
